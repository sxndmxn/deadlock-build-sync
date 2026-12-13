use std::collections::BTreeMap;

use deadlock_data::{Error, ObservationCounts, Result};
use serde_json::Value;

/// A hero has four abilities, and each one takes four upgrades.
pub const ABILITY_COUNT: u8 = 4;
pub const UPGRADES_PER_ABILITY: u8 = 4;
/// A complete ability order has sixteen upgrades.
pub const ABILITY_ORDER_LENGTH: u8 = ABILITY_COUNT * UPGRADES_PER_ABILITY;

/// Returns true when the order upgrades four distinct positive abilities four times each.
#[must_use]
pub fn is_complete_ability_order(ability_ids: &[u64]) -> bool {
    let mut counts = BTreeMap::<u64, usize>::new();
    for ability in ability_ids {
        *counts.entry(*ability).or_default() += 1;
    }
    ability_ids.len() == usize::from(ABILITY_ORDER_LENGTH)
        && counts.len() == usize::from(ABILITY_COUNT)
        && !counts.contains_key(&0)
        && counts
            .values()
            .all(|count| *count == usize::from(UPGRADES_PER_ABILITY))
}

pub fn first_fully_upgraded_ability(path: &[u64]) -> Result<u64> {
    if !is_complete_ability_order(path) {
        return Err(Error::new(
            "Ability path is not a complete four-ability path",
        ));
    }
    let mut counts = BTreeMap::<u64, usize>::new();
    for id in path {
        let count = counts.entry(*id).or_default();
        *count += 1;
        if *count == usize::from(UPGRADES_PER_ABILITY) {
            return Ok(*id);
        }
    }
    Err(Error::new("Ability path does not complete an ability"))
}

/// A complete ability order and the matches that follow it to the end.
#[derive(Clone, Debug)]
pub struct AbilityPath {
    pub ability_ids: Vec<u64>,
    pub matches: u64,
    /// The mean time of each upgrade, or an empty list if no valid times exist.
    pub average_upgrade_times_s: Vec<f64>,
}

#[derive(Default)]
struct AbilityPrefix {
    complete_matches: u64,
    children: BTreeMap<u64, Self>,
    timed_matches: f64,
    mean_times: Vec<f64>,
}

#[derive(Debug)]
struct Observation {
    path: Vec<u64>,
    counts: ObservationCounts,
}

/// Selects the complete order with the most observed matches.
///
/// # Errors
/// Returns an error if a count exceeds the range for summation or weighting.
pub fn select_ability_path(rows: &[Value]) -> Result<Option<AbilityPath>> {
    let mut root = AbilityPrefix::default();
    for row in rows {
        let Some(observation) = parse_observation(row) else {
            continue;
        };
        if !is_complete_ability_order(&observation.path) {
            continue;
        }
        let mut node = &mut root;
        for ability in observation.path {
            node = node.children.entry(ability).or_default();
        }
        node.complete_matches = node
            .complete_matches
            .checked_add(observation.counts.matches)
            .ok_or_else(|| deadlock_data::Error::new("Ability path count exceeds 64 bits"))?;
        node.record_upgrade_times(row, observation.counts.matches)?;
    }
    Ok(best_continuation(&root))
}

impl AbilityPrefix {
    fn record_upgrade_times(&mut self, row: &Value, matches: u64) -> Result<()> {
        let Some(times) = row["avg_upgrade_times_s"]
            .as_array()
            .and_then(|values| values.iter().map(Value::as_f64).collect::<Option<Vec<_>>>())
        else {
            return Ok(());
        };
        if times.len() != usize::from(ABILITY_ORDER_LENGTH)
            || times.iter().any(|time| !time.is_finite() || *time < 0.0)
        {
            return Ok(());
        }
        let weight = deadlock_data::count_as_f64(matches)?;
        self.timed_matches += weight;
        self.mean_times.resize(times.len(), 0.0);
        for (mean, time) in self.mean_times.iter_mut().zip(times) {
            *mean += (time - *mean) * (weight / self.timed_matches);
        }
        Ok(())
    }
}

/// Computes the best complete continuation once for each distinct ability prefix.
fn best_continuation(prefix: &AbilityPrefix) -> Option<AbilityPath> {
    if prefix.complete_matches > 0 {
        return Some(AbilityPath {
            ability_ids: Vec::new(),
            matches: prefix.complete_matches,
            average_upgrade_times_s: prefix.mean_times.clone(),
        });
    }
    let mut best: Option<AbilityPath> = None;
    for (ability, child) in &prefix.children {
        if let Some(mut path) = best_continuation(child)
            && best
                .as_ref()
                .is_none_or(|previous| path.matches > previous.matches)
        {
            path.ability_ids.insert(0, *ability);
            best = Some(path);
        }
    }
    best
}

/// Selects the first fully upgraded ability with the most support in the available orders.
pub fn select_first_maximum(rows: &[Value]) -> Option<u64> {
    let mut matches = BTreeMap::<u64, u128>::new();
    for observation in rows.iter().filter_map(parse_observation) {
        let mut levels = BTreeMap::<u64, u8>::new();
        for ability in observation.path {
            let level = levels.entry(ability).or_default();
            *level += 1;
            if *level == UPGRADES_PER_ABILITY {
                *matches.entry(ability).or_default() += u128::from(observation.counts.matches);
                break;
            }
        }
    }
    matches
        .into_iter()
        .min_by_key(|(id, count)| (std::cmp::Reverse(*count), *id))
        .map(|(id, _)| id)
}

fn parse_observation(row: &Value) -> Option<Observation> {
    let values = row["abilities"].as_array()?;
    if values.is_empty() || values.len() > usize::from(ABILITY_ORDER_LENGTH) {
        return None;
    }
    let path = values
        .iter()
        .map(Value::as_u64)
        .collect::<Option<Vec<_>>>()?;
    let mut ranks = BTreeMap::<u64, u8>::new();
    for ability in &path {
        *ranks.entry(*ability).or_default() += 1;
    }
    if ranks.len() > 4 || ranks.contains_key(&0) || ranks.values().any(|count| *count > 4) {
        return None;
    }
    let counts = ObservationCounts {
        matches: row["matches"].as_u64()?,
        wins: row["wins"].as_u64()?,
        losses: row["losses"].as_u64()?,
    }
    .validate()
    .ok()?;
    (counts.matches > 0).then_some(Observation { path, counts })
}

/// Return the signature and ultimate abilities for one hero.
#[must_use]
pub fn hero_ability_ids(hero_id: u64, assets: &[Value]) -> std::collections::BTreeSet<u64> {
    assets
        .iter()
        .filter(|asset| {
            asset["type"] == "ability"
                && matches!(
                    asset["ability_type"].as_str(),
                    Some("signature" | "ultimate")
                )
                && (asset["hero"].as_u64() == Some(hero_id)
                    || asset["heroes"]
                        .as_array()
                        .is_some_and(|heroes| heroes.iter().any(|id| id.as_u64() == Some(hero_id))))
        })
        .filter_map(|asset| asset["id"].as_u64().filter(|id| *id > 0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reject_invalid_counts_for_selection_and_upgrade_times() -> Result<()> {
        let path = [1, 2, 3, 4].repeat(4);
        let valid = json!({"abilities": path, "wins": 5, "losses": 5, "matches": 10,
            "avg_upgrade_times_s": vec![400; 16]});
        let invalid = json!({"abilities": path, "wins": 0, "losses": 0, "matches": 90,
            "avg_upgrade_times_s": vec![800; 16]});
        let selected =
            select_ability_path(&[valid, invalid])?.ok_or_else(|| Error::new("Missing order"))?;
        assert_eq!(selected.ability_ids, path);
        assert_eq!(selected.matches, 10);
        assert_eq!(selected.average_upgrade_times_s, vec![400.0; 16]);
        Ok(())
    }
}
