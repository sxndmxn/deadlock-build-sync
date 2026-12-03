use std::collections::BTreeMap;

use deadlock_data::{Error, Result};
use deadlock_guides::{
    BuildPresentation, PresentationAbilities, PresentationCategory, PresentationContent,
    PresentationItem,
};
use prost::Message;

use crate::binary_reader::checked_total;
use crate::build_metadata::extract_build;
use crate::protobuf_schema::{
    AbilityOrder, AbilityPurchase, Category, Details, Envelope, HeroBuild, ItemModification,
};

/// Encodes a validated presentation as a Steam hero build.
///
/// # Errors
/// Returns an error for an invalid build identity, ability order, or excessive output size.
pub fn encode_hero_build(
    presentation: &BuildPresentation,
    build_id: u64,
    account_id: u32,
    timestamp: u64,
) -> Result<Vec<u8>> {
    if build_id == 0 || account_id == 0 {
        return Err(Error::new("Build and account IDs must be positive"));
    }
    let content = presentation.content();
    let build = HeroBuild {
        build_id: Some(build_id),
        hero_id: Some(content.hero_id),
        author_account_id: Some(u64::from(account_id)),
        timestamp: Some(timestamp),
        name: Some(content.name.clone()),
        description: Some(content.description.clone()),
        update_timestamp: Some(0),
        version: Some(0),
        source_build_id: Some(0),
        details: Some(build_presentation_details(content)?),
        tag_ids: content.tag_ids.to_vec(),
        published: Some(false),
    };
    checked_total([build.encoded_len()])?;
    Ok(build.encode_to_vec())
}

/// # Errors
/// Returns an error when the encoded build exceeds the binary size limit.
pub fn wrap_hero_build(build: Vec<u8>) -> Result<Vec<u8>> {
    let envelope = Envelope {
        build: Some(build),
        user_data: Some(Vec::new()),
        status: Some(0),
        timestamp: Some(0),
    };
    checked_total([envelope.encoded_len()])?;
    Ok(envelope.encode_to_vec())
}

pub fn same_build_content(previous: &[u8], current: &[u8]) -> Result<bool> {
    let mut previous = decode_hero_build(previous)?;
    let mut current = decode_hero_build(current)?;
    for build in [&mut previous, &mut current] {
        build.timestamp = None;
        omit_default(&mut build.update_timestamp);
        omit_default(&mut build.version);
        omit_default(&mut build.source_build_id);
        omit_default(&mut build.published);
        if let Some(details) = &mut build.details {
            normalize_details(details);
        }
    }
    Ok(previous == current)
}

pub fn matches_presentation(bytes: &[u8], presentation: &BuildPresentation) -> Result<bool> {
    let mut installed = decode_hero_build(bytes)?;
    let expected = presentation.content();
    let mut expected_details = build_presentation_details(expected)?;
    normalize_details(&mut expected_details);
    if let Some(details) = &mut installed.details {
        normalize_details(details);
    }
    Ok(installed.hero_id == Some(expected.hero_id)
        && installed.description.as_ref() == Some(&expected.description)
        && installed.tag_ids == expected.tag_ids
        && installed.details == Some(expected_details))
}

/// Steam may omit optional scalar fields whose value equals the protobuf default.
fn normalize_details(details: &mut Details) {
    for category in &mut details.categories {
        omit_default(&mut category.description);
        omit_default(&mut category.optional);
        for item in &mut category.items {
            omit_default(&mut item.annotation);
        }
    }
    if let Some(order) = &mut details.abilities {
        for purchase in &mut order.purchases {
            omit_default(&mut purchase.annotation);
        }
    }
}

fn omit_default<T: Default + PartialEq>(field: &mut Option<T>) {
    if field.as_ref() == Some(&T::default()) {
        *field = None;
    }
}

fn build_presentation_details(content: &PresentationContent) -> Result<Details> {
    Ok(Details {
        categories: content.categories.iter().map(build_category).collect(),
        abilities: content
            .abilities
            .as_ref()
            .map(build_ability_order)
            .transpose()?,
    })
}

fn build_item_modification(value: &PresentationItem) -> ItemModification {
    ItemModification {
        item_id: Some(value.item_id),
        annotation: Some(value.annotation.clone()),
        required_flex_slots: value.required_flex_slots,
        sell_priority: value.sell_priority,
        imbue_target_ability_id: value.imbue_target_ability_id,
    }
}

fn build_category(value: &PresentationCategory) -> Category {
    Category {
        items: value.items.iter().map(build_item_modification).collect(),
        name: Some(value.name.clone()),
        description: Some(value.description.clone()),
        width: Some(value.width),
        height: Some(value.height),
        optional: Some(value.optional),
    }
}

fn build_ability_order(value: &PresentationAbilities) -> Result<AbilityOrder> {
    let mut counts = BTreeMap::<u64, usize>::new();
    let mut purchases = Vec::with_capacity(value.ability_ids.len());
    for (index, ability_id) in value.ability_ids.iter().enumerate() {
        let count = counts.entry(*ability_id).or_default();
        let (currency_type, delta) = match *count {
            0 => (2, -1),
            1 => (1, -1),
            2 => (1, -2),
            3 => (1, -5),
            _ => {
                return Err(Error::new(
                    "Ability order contains more than four purchases for one ability",
                ));
            }
        };
        *count += 1;
        purchases.push(AbilityPurchase {
            ability_id: Some(*ability_id),
            currency_type: Some(currency_type),
            delta: Some(delta),
            annotation: (index == 0).then(|| value.annotation.clone()),
        });
    }
    Ok(AbilityOrder { purchases })
}

/// Reads an encoded hero build with or without a Steam envelope.
///
/// # Errors
/// Returns an error for malformed protobuf fields.
pub fn decode_hero_build(bytes: &[u8]) -> Result<HeroBuild> {
    HeroBuild::decode(extract_build(bytes)?)
        .map_err(|error| Error::new(format!("Invalid hero build: {error}")))
}
