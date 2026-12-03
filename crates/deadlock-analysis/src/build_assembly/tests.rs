use deadlock_data::{Error, Result};

use super::{AssembledBuild, EffectTable, PHASES, PurchaseMedian, PurchaseMedians, assemble_build};
use crate::item_effects::{HeroLandmarkEffects, ItemAsset, ItemCatalog};

/// Each row gives the item name, price, selection phase, observed window, and component names.
type Purchase = (&'static str, u32, u32, [u32; 2], &'static str);

fn assemble_purchases(purchases: &[Purchase]) -> Result<AssembledBuild> {
    let mut items = Vec::new();
    let mut medians = PurchaseMedians::new();
    for (index, &(name, cost, phase, [lower, upper], components)) in purchases.iter().enumerate() {
        let item_id = u64::try_from(index + 1)?;
        items.push(ItemAsset {
            item_id,
            item_name: name.into(),
            class_name: name.into(),
            tier: if cost >= 3200 { 3 } else { 1 },
            cost,
            slot: "weapon".into(),
            is_active: false,
            component_items_json: components.into(),
        });
        medians.insert(
            (1, item_id),
            PurchaseMedian {
                buy_time_s: f64::from(phase),
                net_worth: lower.midpoint(upper),
                soul_window: [lower, upper],
            },
        );
    }
    let catalog = ItemCatalog::new(items)?;
    let mut table = EffectTable::new();
    for phase in PHASES {
        table.insert(
            (1, phase),
            HeroLandmarkEffects {
                effects: vec![0.1; purchases.len()],
                adoption: purchases
                    .iter()
                    .map(|item| if item.2 == phase { 0.8 } else { 0.0 })
                    .collect(),
                owner_win_rates: vec![0.5; purchases.len()],
                median_spend: 32_000,
                inventory: crate::InventoryEffects::default(),
                observations: 100,
            },
        );
    }
    assemble_build(1, &table, &catalog, &medians)
        .ok_or_else(|| Error::new("Missing purchase order"))
}

#[test]
fn order_mcginnis_purchases_across_phases() -> Result<()> {
    let build = assemble_purchases(&[
        ("Enchanter's Emblem", 1600, 540, [5072, 10_790], "[]"),
        ("Escalating Exposure", 6400, 1200, [16_000, 24_000], "[]"),
        ("Monster Rounds", 800, 1200, [1748, 2320], "[]"),
        ("Mystic Slow", 1600, 1800, [5767, 12_940], "[]"),
        ("Enduring Speed", 1600, 1800, [7929, 13_003], "[]"),
    ])?;
    let names = build
        .core
        .iter()
        .map(|item| item.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(names.first(), Some(&"Monster Rounds"), "{names:?}");
    assert_eq!(names.len(), 5);
    assert_eq!(names.last(), Some(&"Escalating Exposure"), "{names:?}");
    Ok(())
}

#[test]
fn fit_core_costs_within_purchase_windows() -> Result<()> {
    let build = assemble_purchases(&[
        ("Component", 800, 540, [800, 1200], "[]"),
        ("Upgrade", 3200, 1200, [3000, 3400], r#"["Component"]"#),
        ("Other item", 3200, 1800, [3200, 4200], "[]"),
    ])?;
    let names = build
        .core
        .iter()
        .map(|item| item.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(names, ["Component", "Upgrade"]);
    Ok(())
}
