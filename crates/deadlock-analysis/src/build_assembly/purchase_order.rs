use std::cmp::Ordering;
use std::collections::BTreeSet;

use deadlock_guides::BuildItem;

use super::{EffectTable, ItemCatalog, PHASES, PhaseSets, PurchaseMedians, is_legal_inventory};

#[derive(Clone, Default)]
struct PurchaseState {
    owned: BTreeSet<u64>,
    spent: u32,
    net_worth: u32,
}

impl PurchaseState {
    /// Applies the upgrade credit once. Souls that the player saved remain available.
    fn buy(&mut self, item: &BuildItem, catalog: &ItemCatalog, lane_net_worth: u32) -> bool {
        if self
            .owned
            .iter()
            .any(|id| catalog.components[id].contains(&item.item_id))
        {
            return false;
        }
        let credit: u32 = catalog.components[&item.item_id]
            .iter()
            .filter(|id| self.owned.remove(id))
            .filter_map(|id| catalog.asset(*id))
            .map(|asset| asset.cost)
            .sum();
        self.owned.insert(item.item_id);
        self.spent += item.cost.saturating_sub(credit);
        let [lower, upper] = item.soul_window;
        self.net_worth = self.net_worth.max(self.spent).max(lower);
        if self.owned.len() > super::LANE_ITEM_LIMIT {
            self.net_worth = self.net_worth.max(lane_net_worth.saturating_add(1));
        }
        is_legal_inventory(&self.owned, PHASES[2], catalog)
            && (upper == 0 || self.net_worth <= upper)
    }
}

/// Replay CORE purchases with the same inventory and component credits as generation.
pub fn validate_purchase_order(
    core: &[BuildItem],
    catalog: &ItemCatalog,
) -> deadlock_data::Result<()> {
    let mut state = PurchaseState::default();
    for item in core {
        // The catalog has no lane-end estimate. Only enforce known costs and windows.
        if !state.buy(item, catalog, 0)
            || item
                .target_net_worth
                .is_some_and(|target| target < state.net_worth)
        {
            return Err(deadlock_data::Error::new(format!(
                "The CORE purchase order cannot support the target for item {}",
                item.item_id
            )));
        }
        if let Some(target) = item.target_net_worth {
            state.net_worth = target;
        }
    }
    Ok(())
}

/// Keeps a selected item when its purchase fits between earlier selections.
pub(super) fn plan_purchases(
    hero: u64,
    candidates: impl Iterator<Item = BuildItem>,
    table: &EffectTable,
    catalog: &ItemCatalog,
    medians: &PurchaseMedians,
) -> (Vec<BuildItem>, PhaseSets) {
    let lane_net_worth = table
        .get(&(hero, PHASES[0]))
        .map_or(0, |row| row.inventory.net_worth);
    let mut core = Vec::new();
    for candidate in candidates {
        let preferred = core
            .iter()
            .position(|item| compare_windows(&candidate, item, medians, hero) == Ordering::Less)
            .unwrap_or(core.len());
        let mut positions = (0..=core.len()).collect::<Vec<_>>();
        positions.sort_by_key(|index| index.abs_diff(preferred));
        if let Some(index) = positions.into_iter().find(|&index| {
            let mut state = PurchaseState::default();
            core[..index]
                .iter()
                .chain([&candidate])
                .chain(&core[index..])
                .all(|item| state.buy(item, catalog, lane_net_worth))
        }) {
            core.insert(index, candidate);
        }
    }
    let states = set_purchase_targets(&mut core, catalog, lane_net_worth);
    let mut phase_sets = PhaseSets::new();
    let mut purchased = 0;
    for phase in PHASES {
        let Some(effects) = table.get(&(hero, phase)) else {
            continue;
        };
        while let Some(state) = states.get(purchased) {
            if state.spent > effects.median_spend
                || (effects.inventory.net_worth > 0
                    && state.net_worth > effects.inventory.net_worth)
                || !is_legal_inventory(&state.owned, phase, catalog)
            {
                break;
            }
            purchased += 1;
        }
        let owned = states[..purchased]
            .last()
            .map(|state| state.owned.clone())
            .unwrap_or_default();
        phase_sets.insert(phase, owned);
    }
    (core, phase_sets)
}

fn compare_windows(a: &BuildItem, b: &BuildItem, medians: &PurchaseMedians, hero: u64) -> Ordering {
    let key = |item: &BuildItem| {
        let [_, upper] = item.soul_window;
        (upper == 0, upper, item.median_net_worth, item.phase_s)
    };
    let time = |item: &BuildItem| {
        medians
            .get(&(hero, item.item_id))
            .map_or(f64::MAX, |row| row.buy_time_s)
    };
    key(a)
        .cmp(&key(b))
        .then_with(|| time(a).total_cmp(&time(b)))
}

/// Chooses targets near the median within the windows of all subsequent purchases.
fn set_purchase_targets(
    core: &mut [BuildItem],
    catalog: &ItemCatalog,
    lane_net_worth: u32,
) -> Vec<PurchaseState> {
    let mut deadline = u32::MAX;
    for item in core.iter_mut().rev() {
        let upper = item.soul_window[1];
        if upper > 0 {
            deadline = deadline.min(upper);
            item.target_net_worth = Some(item.median_net_worth.min(deadline));
        }
    }
    let mut state = PurchaseState::default();
    core.iter_mut()
        .map(|item| {
            let fits = state.buy(item, catalog, lane_net_worth);
            debug_assert!(fits);
            if let Some(target) = &mut item.target_net_worth {
                state.net_worth = state.net_worth.max(*target);
                *target = state.net_worth;
            }
            state.clone()
        })
        .collect()
}
