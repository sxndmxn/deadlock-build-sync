use deadlock_data::{Error, Result};
use deadlock_guides::{HeroBuildCatalog, hero_ability_ids, is_complete_ability_order};
use serde_json::Value;

use crate::build_assembly::validate_purchase_order;
use crate::item_effects::{ItemAsset, ItemCatalog};
use crate::item_imbues::is_current_target;
use crate::sources::{is_shop_item, validate_shop};

/// Check the selected builds against the assets of the same client version.
///
/// # Errors
/// Returns an error for unknown assets, invalid imbues or unaffordable purchase targets.
pub fn validate_catalog_assets(catalog: &HeroBuildCatalog, assets: &[Value]) -> Result<()> {
    // This also guarantees that CORE items are distinct before replaying purchases.
    catalog.validate()?;
    let rows = assets
        .iter()
        .filter(|row| is_shop_item(row))
        .cloned()
        .collect::<Vec<_>>();
    validate_shop(&rows)?;
    let items = rows
        .iter()
        .map(ItemAsset::from_shop_row)
        .collect::<Result<Vec<_>>>()?;
    let shop = ItemCatalog::new(items)?;
    let mut problems = Vec::new();
    for hero in &catalog.heroes {
        let ids = hero_ability_ids(hero.hero_id, assets);
        if !hero.ability_ids.is_empty()
            && (!is_complete_ability_order(&hero.ability_ids)
                || hero.ability_ids.iter().any(|id| !ids.contains(id)))
        {
            problems.push(format!("Invalid ability order for {}", hero.hero_name));
        }
        let mut valid_items = true;
        for item in hero.items() {
            if !shop.asset(item.item_id).is_some_and(|asset| {
                (asset.cost, asset.tier, &asset.item_name) == (item.cost, item.tier, &item.name)
            }) {
                valid_items = false;
                problems.push(format!(
                    "Invalid shop item {} for {}",
                    item.item_id, hero.hero_name
                ));
            }
            if let Some(target) = &item.imbue_target
                && !is_current_target(hero.hero_id, item.item_id, target.ability_id, assets)
            {
                problems.push(format!(
                    "Invalid imbue ability {} for item {} on {}",
                    target.ability_id, item.item_id, hero.hero_name
                ));
            }
        }
        if valid_items
            && catalog.schema_version >= 12
            && let Err(error) = validate_purchase_order(&hero.core, &shop)
        {
            problems.push(error.context(&hero.hero_name).to_string());
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(Error::new(problems.join("\n")))
    }
}
