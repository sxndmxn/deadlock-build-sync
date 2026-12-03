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
}

#[derive(Default)]
struct AbilityPrefix {
    complete_matches: u64,
    children: BTreeMap<u64, Self>,
}

#[derive(Debug)]
struct Observation {
    path: Vec<u64>,
    counts: ObservationCounts,
}

/// Selects the complete order with the most observed matches.
///
/// # Errors
/// Returns an error when the total match count exceeds 64 bits.
pub fn select_ability_path(rows: &[Value]) -> Result<Option<AbilityPath>> {
    let mut root = AbilityPrefix::default();
    for observation in rows.iter().filter_map(parse_observation) {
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
    }
    Ok(best_continuation(&root))
}

/// Computes the best complete continuation once for each distinct ability prefix.
fn best_continuation(prefix: &AbilityPrefix) -> Option<AbilityPath> {
    if prefix.complete_matches > 0 {
        return Some(AbilityPath {
            ability_ids: Vec::new(),
            matches: prefix.complete_matches,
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
