//! The sentences and number formats that describe a build.
//!
//! Steam and Markdown use the same purchase guidance and evidence.

use deadlock_data::{Error, Rank, RankRange, Result};

use crate::build_title::MAX_BUILD_NAME_CHARACTERS;
use crate::hero_build::{
    BuildContrast, CONTRAST_BETTER_Z, HeroBuild, HeroBuildCatalog, log_odds_to_win_points,
};

/// The sentence that names the ability focus, the key item, and the power spike.
///
/// # Errors
/// Returns an error when the key item is not in CORE.
pub fn play_around(build: &HeroBuild) -> Result<String> {
    let key_item = build
        .key_item()
        .ok_or_else(|| Error::new("Build key item is not in CORE"))?;
    let ability = build
        .ability_focus
        .as_ref()
        .map(|focus| focus.name.as_str())
        .or(build.key_ability_name.as_deref());
    let focus = ability.map_or_else(
        || key_item.name.clone(),
        |name| format!("{name} with {}", key_item.name),
    );
    Ok(if build.power_spike_net_worth > 0 {
        format!(
            "Play around {focus} at about {} net worth.",
            format_souls(build.power_spike_net_worth)
        )
    } else {
        format!("Play around {focus} when the key item is ready. Purchase timing is unknown.")
    })
}

/// The sentence that names the first ability to upgrade to the maximum, when known.
#[must_use]
pub fn ability_order(build: &HeroBuild) -> Option<String> {
    build
        .key_ability_name
        .as_ref()
        .filter(|_| !build.ability_ids.is_empty())
        .map(|ability| format!("Ability order: max {ability} first."))
}

/// The sentence that states the owner matches of an additional build.
///
/// # Errors
/// Returns an error when the key item is not in CORE.
pub fn variant_note(build: &HeroBuild) -> Result<Option<String>> {
    if build.variant_id.is_none() {
        return Ok(None);
    }
    let key_item = build
        .key_item()
        .ok_or_else(|| Error::new("Build key item is not in CORE"))?;
    Ok(Some(format!(
        "Item choices use {} player matches with {} at 20 or 30 minutes.",
        build.observations, key_item.name
    )))
}

/// Only the ownership check needs the earlier evidence text and BEST rule.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GuideFormat {
    Current,
    Legacy,
}

impl GuideFormat {
    pub fn win_points(self, coefficient: f64) -> f64 {
        match self {
            Self::Current => log_odds_to_win_points(coefficient),
            Self::Legacy => 25.0 * coefficient,
        }
    }

    pub fn contrast(self, build: &HeroBuild) -> Option<&BuildContrast> {
        match self {
            Self::Current => build.supported_contrast(),
            Self::Legacy => build.main_contrast.as_ref(),
        }
    }

    pub fn is_better(self, contrast: &BuildContrast) -> bool {
        match self {
            Self::Current => contrast.is_better(),
            Self::Legacy => contrast.z() >= CONTRAST_BETTER_Z,
        }
    }

    fn is_best(self, build: &HeroBuild, catalog: &HeroBuildCatalog) -> bool {
        build.is_best_with_rule(catalog, |contrast| self.is_better(contrast))
    }
}

/// The start of the title of the BEST build of a hero with several builds.
const BEST_TITLE_PREFIX: &str = "BEST ";

/// Returns the build title, with the BEST mark when the build is the BEST build of its hero.
///
/// When the mark and the title exceed the title limit, the marked title names the key item only.
#[must_use]
pub fn display_title(build: &HeroBuild, catalog: &HeroBuildCatalog) -> String {
    format_title(build, catalog, GuideFormat::Current)
}

pub fn format_title(build: &HeroBuild, catalog: &HeroBuildCatalog, format: GuideFormat) -> String {
    if !format.is_best(build, catalog) {
        return build.title.clone();
    }
    std::iter::once(build.title.as_str())
        .chain(build.key_item().map(|item| item.name.as_str()))
        .map(|title| format!("{BEST_TITLE_PREFIX}{title}"))
        .find(|title| title.chars().count() <= MAX_BUILD_NAME_CHARACTERS)
        .unwrap_or_else(|| build.title.clone())
}

/// The sentence that states the result of the held-out test against the main build of the hero.
///
/// The Markdown export states this sentence before the numbers. A hero with one build has no
/// sentence.
#[must_use]
pub fn main_comparison(
    build: &HeroBuild,
    catalog: &HeroBuildCatalog,
    format: GuideFormat,
) -> Option<String> {
    let several = catalog
        .heroes
        .iter()
        .filter(|other| other.hero_id == build.hero_id)
        .nth(1)
        .is_some();
    if build.variant_id.is_none() {
        return several.then(|| {
            if format.is_best(build, catalog) {
                "BEST: no additional build of this hero tested better than this main build.".into()
            } else {
                "An additional build of this hero tested better than this main build.".into()
            }
        });
    }
    let Some(contrast) = format.contrast(build) else {
        if format == GuideFormat::Legacy && catalog.schema_version < 13 {
            return Some("Not tested against the main build: too few test matches.".into());
        }
        return Some("Comparison unavailable.".into());
    };
    Some(if !format.is_better(contrast) {
        "Tested against the main build: no clear difference.".into()
    } else if format.is_best(build, catalog) {
        "BEST: tested better than the main build.".into()
    } else {
        "Tested better than the main build.".into()
    })
}

/// The sentence that states the approximate win rate difference of players with the build,
/// against players without it, at equal net worth.
///
/// The value uses the label estimate of the held-out test. It is an association, not a cause.
/// An untested build has no sentence.
#[must_use]
pub fn win_rate(build: &HeroBuild, format: GuideFormat) -> Option<String> {
    (build.evaluation.standard_error > 0.0).then(|| {
        format!(
            "Win rate difference at equal net worth: about {:+.1} points.",
            format.win_points(build.evaluation.agreement_coefficient)
        )
    })
}

/// The stat lines of the Steam description: labels and numbers, without sentences.
///
/// Each win rate label names its baseline. The values and their rounding equal the Markdown
/// export, which explains them.
///
/// # Errors
/// Returns an error when the key item is not in CORE, or the cohort has an invalid badge or
/// timestamp.
pub fn build_stats(build: &HeroBuild, catalog: &HeroBuildCatalog) -> Result<Vec<String>> {
    let key_item = build
        .key_item()
        .ok_or_else(|| Error::new("Build key item is not in CORE"))?;
    let [since, as_of] = catalog.cohort.dates()?;
    let mut lines = Vec::new();
    if build.evaluation.standard_error > 0.0 {
        lines.push(format!(
            "WIN RATE VS NO CORE: {:+.1} pts at equal net worth",
            log_odds_to_win_points(build.evaluation.agreement_coefficient)
        ));
    }
    if build.variant_id.is_some() {
        lines.push(build.supported_contrast().map_or_else(
            || "WIN RATE VS MAIN BUILD: Comparison unavailable".into(),
            |contrast| {
                format!(
                    "WIN RATE VS MAIN BUILD: {:+.1} pts, z={:.1}",
                    log_odds_to_win_points(contrast.coefficient),
                    contrast.z()
                )
            },
        ));
    }
    lines.extend([
        if build.power_spike_net_worth == 0 {
            format!("POWER SPIKE: buy {} (net worth unavailable)", key_item.name)
        } else {
            format!(
                "POWER SPIKE: {} at {}",
                key_item.name,
                format_souls(build.power_spike_net_worth)
            )
        },
        format!(
            "CONFIDENCE: {}, n={}",
            build.evaluation.confidence.label(),
            build.evaluation.observations
        ),
        format!("DATA: {}, {since} to {as_of}", rank_label(catalog)?),
    ]);
    Ok(lines)
}

/// The evidence sentence: the confidence label, the test, the rank range, and the match window.
///
/// # Errors
/// Returns an error when the cohort has an invalid badge or timestamp.
pub fn evidence(build: &HeroBuild, catalog: &HeroBuildCatalog) -> Result<String> {
    let [since, as_of] = catalog.cohort.dates()?;
    Ok(format!(
        "Evidence: {} ({}, n={}). Ranked • {} • {since} to {as_of}.",
        build.evaluation.confidence.label(),
        if build.evaluation.hero_estimate.is_some() {
            "held-out test pooled with all heroes"
        } else {
            "held-out test"
        },
        build.evaluation.observations,
        rank_label(catalog)?
    ))
}

/// The rank range of the catalog as text, for example `Ritualist I–Eternus V`.
///
/// # Errors
/// Returns an error when a badge is not a rank.
pub fn rank_label(catalog: &HeroBuildCatalog) -> Result<String> {
    Ok(RankRange {
        minimum: Rank::try_from(catalog.cohort.minimum_badge)?,
        maximum: Rank::try_from(catalog.cohort.maximum_badge)?,
    }
    .label())
}

/// The game phase of a landmark time: early game to 10 minutes, mid game to 25 minutes.
#[must_use]
pub const fn phase_label(phase_s: u32) -> &'static str {
    match phase_s {
        0..=600 => "EARLY GAME",
        601..=1500 => "MID GAME",
        _ => "LATE GAME",
    }
}

/// Souls in thousands, for example `18k`. Values below 1000 stay exact.
#[must_use]
fn format_souls(value: u32) -> String {
    if value >= 1000 {
        format!("{}k", (u64::from(value) + 500) / 1000)
    } else {
        value.to_string()
    }
}

/// Shows both measured net worth limits in souls.
#[must_use]
pub fn format_soul_window([lower, upper]: [u32; 2]) -> String {
    if upper == 0 && lower == 0 {
        return "unavailable".into();
    }
    if lower.is_multiple_of(1000) && upper.is_multiple_of(1000) {
        return format!("{}k-{}k", lower / 1000, upper / 1000);
    }
    format!("{lower}-{upper}")
}

#[cfg(test)]
mod tests {
    use super::format_soul_window;

    #[test]
    fn show_measured_window_endpoints() {
        assert_eq!(format_soul_window([1748, 2320]), "1748-2320");
    }
}
