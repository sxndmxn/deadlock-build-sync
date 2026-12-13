use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use deadlock_data::{Error, Patch, Result, atomic_write_json, count_as_f64, date_text, read_json};
use serde::{Deserialize, Serialize};

use crate::ability_order::{first_fully_upgraded_ability, is_complete_ability_order};

pub const HERO_BUILD_SCHEMA_VERSION: u32 = 13;
pub const HERO_BUILD_METHOD: &str = "purchase-windows-v2";
/// Schema 13 uses 12 distinct heroes per match and at most five landmarks per hero.
const PLAYERS_PER_MATCH: u64 = 12;
const LANDMARKS_PER_HERO_MATCH: u64 = 5;
/// The largest number of items in one counter panel.
pub const MAXIMUM_COUNTER_ITEMS: usize = 4;
/// A counter phase with a z value below this limit contradicts the counter effect.
pub const COUNTER_CONTRADICTION_Z: f64 = -2.0;
/// An additional build with a contrast z value at or below this limit tests worse than the main
/// build, and production removes it. See E41 in `docs/research-log.md`.
pub const CONTRAST_REMOVAL_Z: f64 = -2.0;
/// An additional build with a contrast z value at or above this limit tests better than the
/// main build.
pub const CONTRAST_BETTER_Z: f64 = 2.0;

/// All hero builds from one source snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroBuildCatalog {
    pub schema_version: u32,
    pub method: String,
    /// The selection rules of this catalog. Schema 10 always records them. Older catalogs
    /// recorded only rules that differed from their defaults. See `HeroBuildCatalog::rules`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<BuildRules>,
    pub client_version: u64,
    pub patch: Patch,
    pub cohort: BuildCohort,
    /// Run evidence for each counter item group that passed its test.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counter_evidence: Vec<CounterEvidence>,
    pub heroes: Vec<HeroBuild>,
}

/// The selection rules that production can change from the command line.
///
/// The defaults are the tested rules of `docs/build-method.md`. A change of a default needs a
/// research-log entry on a second patch. E40 changed the distinct item count from 2 to 1 on one
/// patch, at the owner's request for more build varieties. The next patch must repeat E40.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildRules {
    /// The expensive CORE items that an additional build and each installed build must each
    /// have without the other.
    pub variant_distinct_items: usize,
    /// The smallest share of the combined unique expensive item cost that must differ between
    /// an additional build and each installed build.
    pub variant_separation: f64,
}

impl Default for BuildRules {
    fn default() -> Self {
        Self {
            variant_distinct_items: 1,
            variant_separation: 0.30,
        }
    }
}

impl BuildRules {
    /// The default rules before catalog schema 10. An older catalog without rules used them.
    #[must_use]
    pub const fn legacy() -> Self {
        Self {
            variant_distinct_items: 2,
            variant_separation: 0.30,
        }
    }

    /// # Errors
    /// Returns an error when a rule is outside its range.
    pub fn validate(&self) -> Result<()> {
        if self.variant_distinct_items == 0 {
            return Err(Error::new(
                "Additional builds need at least one distinct item",
            ));
        }
        if !(0.0..=1.0).contains(&self.variant_separation) {
            return Err(Error::new(
                "The variant separation must be a share from 0 to 1",
            ));
        }
        Ok(())
    }
}

/// The enemy team property that a counter panel answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterTarget {
    /// The enemy team deals mostly weapon damage.
    Weapon,
    /// The enemy team deals mostly spirit damage.
    Spirit,
    /// The enemy team owns many healing and lifesteal items.
    Sustain,
}

impl CounterTarget {
    #[must_use]
    pub const fn panel_name(self) -> &'static str {
        match self {
            Self::Weapon => "VS WEAPON",
            Self::Spirit => "VS SPIRIT",
            Self::Sustain => "VS SUSTAIN",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Weapon => "weapon",
            Self::Spirit => "spirit",
            Self::Sustain => "sustain",
        }
    }

    /// Describes the match condition in which the panel applies.
    #[must_use]
    pub const fn condition(self) -> &'static str {
        match self {
            Self::Weapon => "most enemy damage is weapon damage",
            Self::Spirit => "most enemy damage is spirit damage",
            Self::Sustain => "the enemy team buys healing and lifesteal items",
        }
    }
}

/// Run evidence that the items of one group win more against one enemy team property.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CounterEvidence {
    pub target: CounterTarget,
    pub phases: Vec<CounterPhase>,
}

/// The counter test of one item group at one phase landmark.
///
/// The coefficient is the change in log-odds for each owned group item when the enemy
/// condition of this target is one standard deviation above its mean.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CounterPhase {
    pub phase_s: u32,
    pub coefficient: f64,
    pub standard_error: f64,
    pub observations: u64,
}

/// Counter items that this hero buys against one enemy team property.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CounterPanel {
    pub target: CounterTarget,
    pub items: Vec<BuildItem>,
}

impl CounterPhase {
    /// Returns the coefficient divided by its standard error.
    #[must_use]
    pub fn z(&self) -> f64 {
        self.coefficient / self.standard_error
    }
}

impl CounterEvidence {
    /// Returns true unless a phase contradicts the counter effect with a z value below −2.
    ///
    /// Four patches confirmed the effect. Thus, a short run with weak evidence keeps the panel,
    /// and only clear contrary evidence removes it. See E7 in `docs/research-log.md`.
    #[must_use]
    pub fn is_supported(&self) -> bool {
        self.phases
            .iter()
            .all(|phase| phase.z() >= COUNTER_CONTRADICTION_Z)
    }

    /// # Errors
    /// Returns an error for invalid values or a phase that contradicts the counter effect.
    pub fn validate(&self) -> Result<()> {
        if self.phases.is_empty()
            || self.phases.iter().any(|phase| {
                !phase.coefficient.is_finite()
                    || !phase.standard_error.is_finite()
                    || phase.standard_error <= 0.0
                    || phase.observations == 0
            })
            || !self.is_supported()
        {
            return Err(Error::new(
                "Counter evidence requires valid phases without a contradiction",
            ));
        }
        Ok(())
    }
}

/// The matches that the builds use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildCohort {
    pub minimum_badge: u16,
    pub maximum_badge: u16,
    /// The first match start time, as an RFC 3339 timestamp in UTC.
    pub since: String,
    /// The last match end time, as an RFC 3339 timestamp in UTC.
    pub as_of: String,
    pub player_matches: u64,
}

impl BuildCohort {
    /// Returns the UTC dates of the first and last match, as `YYYY-MM-DD`.
    ///
    /// # Errors
    /// Returns an error when a timestamp is malformed.
    pub fn dates(&self) -> Result<[String; 2]> {
        Ok([date_text(&self.since)?, date_text(&self.as_of)?])
    }

    fn validate(&self) -> Result<()> {
        if self.minimum_badge > self.maximum_badge {
            return Err(Error::new("Hero build cohort has an invalid rank range"));
        }
        self.dates()
            .map(|_| ())
            .map_err(|error| error.context("Hero build cohort has an invalid timestamp"))
    }
}

/// One hero build: the CORE purchase order and situational items for each tier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroBuild {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub generic: bool,
    pub hero_id: u64,
    pub hero_name: String,
    /// A stable variant identity. Older builds use the main variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<String>,
    pub title: String,
    pub tag_ids: [u64; 3],
    pub key_ability_name: Option<String>,
    pub ability_focus: Option<AbilityFocus>,
    pub core: Vec<BuildItem>,
    pub situational: Vec<BuildItem>,
    pub key_item_id: u64,
    pub power_spike_net_worth: u32,
    pub ability_ids: Vec<u64>,
    pub ability_matches: u64,
    pub evaluation: BuildEvaluation,
    pub observations: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<CounterPanel>,
    /// The held-out test of an additional build against the main build of its hero.
    /// A main build has none. An additional build has none when its test has too few states.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_contrast: Option<BuildContrast>,
}

/// The held-out contrast of an additional build with the main build of its hero.
///
/// The coefficient is the log-odds change when the player owns the items that only the additional
/// build has, instead of the items that only the main build has, in similar game states.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildContrast {
    pub coefficient: f64,
    pub standard_error: f64,
    pub observations: u64,
    /// Catalogs before schema 13 did not record the match counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<ContrastSupport>,
}

/// Each match can support only one side of a comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContrastSupport {
    pub main_matches: u64,
    pub variant_matches: u64,
}

impl ContrastSupport {
    #[must_use]
    pub fn is_sufficient(self, observations: u64) -> bool {
        self.has_required_counts(observations, observations)
    }

    fn has_required_counts(self, observations: u64, hero_matches: u64) -> bool {
        observations >= 200
            && self.main_matches >= 20
            && self.variant_matches >= 20
            && self
                .main_matches
                .checked_add(self.variant_matches)
                .is_some_and(|total| total <= observations && total <= hero_matches)
    }
}

impl BuildContrast {
    /// Returns the coefficient divided by its standard error.
    #[must_use]
    pub fn z(&self) -> f64 {
        self.coefficient / self.standard_error
    }

    /// Returns true when the additional build tests better than the main build.
    #[must_use]
    pub fn is_better(&self) -> bool {
        self.has_support() && self.z() >= CONTRAST_BETTER_Z
    }

    /// Returns true when the additional build tests worse than the main build.
    #[must_use]
    pub fn is_worse(&self) -> bool {
        self.has_support() && self.z() <= CONTRAST_REMOVAL_Z
    }

    fn has_support(&self) -> bool {
        self.support
            .is_some_and(|support| support.is_sufficient(self.observations))
    }

    fn validate(&self) -> Result<()> {
        if !self.coefficient.is_finite()
            || !self.standard_error.is_finite()
            || self.standard_error <= 0.0
            || self.observations == 0
            || !self.z().is_finite()
            || self.z() <= CONTRAST_REMOVAL_Z
        {
            return Err(Error::new(
                "Build contrast requires valid values and no worse result than the main build",
            ));
        }
        Ok(())
    }
}

/// Returns the change in percentage points from a 50% baseline.
/// This equals 100 times the difference between the logistic probability and 0.5.
#[must_use]
pub fn log_odds_to_win_points(log_odds: f64) -> f64 {
    50.0 * (log_odds / 2.0).tanh()
}

/// One item with the values that place it in the build.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildItem {
    pub item_id: u64,
    pub name: String,
    pub tier: u8,
    pub cost: u32,
    pub phase_s: u32,
    /// Phase ownership in the assembly cohort. This value controls item selection.
    pub adoption: f64,
    /// Phase owner win rate in the assembly cohort. Display rates use purchase statistics.
    pub win_rate: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statistics: Option<ItemStatistics>,
    pub effect: f64,
    pub median_net_worth: u32,
    /// The net worth at which the player can buy this CORE item in the planned order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_net_worth: Option<u32>,
    /// The lower and upper quartile of net worth at the first purchase.
    pub soul_window: [u32; 2],
    pub imbue_target: Option<ImbueTarget>,
}

/// Full hero cohort counts. Each player match counts once for each purchased item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemStatistics {
    pub hero_matches: u64,
    pub buyer_matches: u64,
    pub buyer_wins: u64,
}

impl ItemStatistics {
    /// # Errors
    /// Returns an error for empty or inconsistent counts.
    pub fn validate(&self) -> Result<()> {
        if self.buyer_wins > self.buyer_matches || self.buyer_matches > self.hero_matches {
            return Err(Error::new("Item purchase statistics have invalid counts"));
        }
        Ok(())
    }
}

impl BuildItem {
    /// Formats buyer win rate and purchase rate with their counts.
    /// Legacy items without purchase counts have no display rates.
    ///
    /// # Errors
    /// Returns an error when purchase counts are invalid.
    pub fn describe_rates(&self) -> Result<[String; 2]> {
        let Some(statistics) = &self.statistics else {
            return Ok(["unavailable".into(), "unavailable".into()]);
        };
        statistics.validate()?;
        let format_rate = |count, total| -> Result<String> {
            if total == 0 {
                return Ok("unavailable (0/0)".into());
            }
            let rate = 100.0 * count_as_f64(count)? / count_as_f64(total)?;
            Ok(format!("{rate:.1}% ({count}/{total})"))
        };
        Ok([
            format_rate(statistics.buyer_wins, statistics.buyer_matches)?,
            format_rate(statistics.buyer_matches, statistics.hero_matches)?,
        ])
    }
}

/// The selected native imbue target and its first-purchase evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImbueTarget {
    pub ability_id: u64,
    pub matches: u64,
    pub observations: u64,
}

/// An inferred ability focus supported by direct ability improvements in CORE.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityFocus {
    pub ability_id: u64,
    pub name: String,
    pub supporting_item_ids: Vec<u64>,
}

impl AbilityFocus {
    pub(crate) fn validate(&self, build: &HeroBuild) -> Result<()> {
        let items = self.supporting_item_ids.iter().collect::<BTreeSet<_>>();
        if self.ability_id == 0
            || self.name.trim().is_empty()
            || !build.ability_ids.contains(&self.ability_id)
            || items.is_empty()
            || items.len() != self.supporting_item_ids.len()
        {
            return Err(Error::new(
                "Ability focus has an invalid identity or item list",
            ));
        }
        for item_id in &self.supporting_item_ids {
            if !build.core.iter().any(|item| {
                item.item_id == *item_id
                    && item
                        .imbue_target
                        .as_ref()
                        .is_some_and(|target| target.ability_id == self.ability_id)
            }) {
                return Err(Error::new(
                    "Ability focus lacks a matching CORE imbue target",
                ));
            }
        }
        if !build.supports_ability_focus(self.ability_id, &self.supporting_item_ids) {
            return Err(Error::new(
                "Ability focus lacks key item, CORE item, or ability order support",
            ));
        }
        Ok(())
    }
}

impl ImbueTarget {
    /// # Errors
    /// Returns an error unless at least 20 observations support a positive target with a strict majority.
    pub fn validate(&self) -> Result<()> {
        if self.ability_id == 0
            || self.matches < 20
            || self.matches > self.observations
            || self.matches <= self.observations / 2
        {
            return Err(Error::new(
                "Item imbue target has insufficient or invalid evidence",
            ));
        }
        Ok(())
    }
}

/// Held-out test of the build: the win association of following it in similar game states.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildEvaluation {
    pub agreement_coefficient: f64,
    pub standard_error: f64,
    pub observations: u64,
    pub confidence: Confidence,
    /// The test of this build alone, before the pull toward comparable builds of all heroes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero_estimate: Option<HeroEstimate>,
}

/// The agreement coefficient of one build's own held-out test.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroEstimate {
    pub agreement_coefficient: f64,
    pub standard_error: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Strong,
    Moderate,
    Limited,
}

impl Confidence {
    /// Classifies a held-out agreement coefficient by its distance from zero.
    #[must_use]
    pub fn classify(coefficient: f64, standard_error: f64) -> Self {
        if 2.0f64.mul_add(-standard_error, coefficient) > 0.0 {
            Self::Strong
        } else if coefficient > 0.0 {
            Self::Moderate
        } else {
            Self::Limited
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Strong => "strong",
            Self::Moderate => "moderate",
            Self::Limited => "limited",
        }
    }
}

impl HeroBuild {
    /// Returns the managed Steam build identity for this hero and variant.
    #[must_use]
    pub fn path_id(&self) -> String {
        format!(
            "{}-{}",
            self.hero_id,
            self.variant_id.as_deref().unwrap_or("main")
        )
    }

    #[must_use]
    pub fn key_item(&self) -> Option<&BuildItem> {
        self.core
            .iter()
            .find(|item| item.item_id == self.key_item_id)
    }

    /// Returns true when the key item, two CORE items, or the ability order supports the focus.
    pub(crate) fn supports_ability_focus(&self, ability_id: u64, supporting_items: &[u64]) -> bool {
        supporting_items.contains(&self.key_item_id)
            || supporting_items.len() >= 2
            || first_fully_upgraded_ability(&self.ability_ids).ok() == Some(ability_id)
    }

    /// Returns the CORE, situational, and counter items of the build.
    pub fn items(&self) -> impl Iterator<Item = &BuildItem> {
        self.core
            .iter()
            .chain(&self.situational)
            .chain(self.counters.iter().flat_map(|panel| &panel.items))
    }

    /// Returns the CORE, situational, and counter items of the build for changes.
    pub fn items_mut(&mut self) -> impl Iterator<Item = &mut BuildItem> {
        self.core
            .iter_mut()
            .chain(&mut self.situational)
            .chain(self.counters.iter_mut().flat_map(|panel| &mut panel.items))
    }

    pub(crate) fn supported_contrast(&self) -> Option<&BuildContrast> {
        self.main_contrast
            .as_ref()
            .filter(|contrast| contrast.has_support())
    }

    /// Returns true when this build is the BEST build of a hero with several builds.
    ///
    /// The BEST build is the additional build with the largest contrast z value of 2 or more.
    /// Without such a build, the main build is the BEST build. A hero with one build has none.
    #[must_use]
    pub fn is_best(&self, catalog: &HeroBuildCatalog) -> bool {
        self.is_best_with_rule(catalog, BuildContrast::is_better)
    }

    pub(crate) fn is_best_with_rule(
        &self,
        catalog: &HeroBuildCatalog,
        is_better: impl Fn(&BuildContrast) -> bool,
    ) -> bool {
        let builds = catalog
            .heroes
            .iter()
            .filter(|build| build.hero_id == self.hero_id)
            .collect::<Vec<_>>();
        if builds.len() < 2 {
            return false;
        }
        let best = builds
            .iter()
            .filter_map(|build| {
                build
                    .main_contrast
                    .as_ref()
                    .filter(|contrast| is_better(contrast))
                    .map(|contrast| (*build, contrast.z()))
            })
            .max_by(|first, second| first.1.total_cmp(&second.1))
            .map(|(build, _)| build)
            .or_else(|| {
                builds
                    .iter()
                    .copied()
                    .find(|build| build.variant_id.is_none())
            });
        best.is_some_and(|best| best.path_id() == self.path_id())
    }
}

impl HeroBuildCatalog {
    /// Returns the selection rules of the catalog. An older catalog without rules used the
    /// legacy defaults.
    #[must_use]
    pub fn rules(&self) -> BuildRules {
        self.rules.unwrap_or_else(BuildRules::legacy)
    }

    /// # Errors
    /// Returns an error when the file is missing, malformed, or fails validation.
    pub fn read(path: &Path) -> Result<Self> {
        let catalog: Self = serde_json::from_value(read_json(path)?)?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// # Errors
    /// Returns an error when validation or the atomic write fails.
    pub fn write(&self, path: &Path) -> Result<()> {
        self.validate()?;
        atomic_write_json(path, &serde_json::to_value(self)?)
    }

    /// # Errors
    /// Returns an error for an unsupported schema or method, repeated build paths, or an invalid build.
    pub fn validate(&self) -> Result<()> {
        let current =
            self.schema_version == HERO_BUILD_SCHEMA_VERSION && self.method == HERO_BUILD_METHOD;
        let legacy = match (self.schema_version, self.method.as_str()) {
            (5, "item-effect-ridge-v1") => {
                self.heroes.iter().all(|build| build.variant_id.is_none())
            }
            (6, "item-effect-variants-v1")
            | (7, "item-effect-variants-v2")
            | (8 | 9, "item-effect-counters-v1")
            | (10, "item-effect-contrasts-v1")
            | (11, "inventory-effects-v1")
            | (12, "purchase-windows-v1") => true,
            _ => false,
        };
        self.rules().validate()?;
        if self.schema_version >= 10 && self.rules.is_none() {
            return Err(Error::new(
                "Current hero builds require their selection rules",
            ));
        }
        if self.heroes.is_empty() {
            return Err(Error::new("Hero build catalog has no builds"));
        }
        let mut targets = BTreeSet::new();
        for evidence in &self.counter_evidence {
            evidence.validate()?;
            if !targets.insert(evidence.target) {
                return Err(Error::new("Counter evidence repeats a damage type"));
            }
        }
        if !current && !legacy {
            return Err(Error::new(
                "Hero builds use another schema or method. Run deadlock-build-sync sync",
            ));
        }
        self.patch.validate()?;
        self.cohort.validate()?;
        let mut paths = BTreeSet::new();
        let mut names = BTreeMap::new();
        for hero in &self.heroes {
            if !paths.insert((hero.hero_id, hero.path_id())) {
                return Err(Error::new("Hero builds repeat a hero and build path pair"));
            }
            if names
                .insert(hero.hero_id, &hero.hero_name)
                .is_some_and(|name| name != &hero.hero_name)
            {
                return Err(Error::new(
                    "Build variants use different names for the same hero",
                ));
            }
            if self.schema_version >= 11
                && hero
                    .key_ability_name
                    .as_deref()
                    .is_none_or(|name| name.trim().is_empty())
            {
                return Err(Error::new("Current builds require a key ability name"));
            }
            validate_hero(hero)?;
            if self.schema_version >= 12 {
                validate_purchase_targets(hero)?;
            }
            validate_counters(hero, &targets)?;
        }
        if self
            .heroes
            .iter()
            .filter(|hero| hero.variant_id.is_none())
            .count()
            != names.len()
        {
            return Err(Error::new("Each hero requires exactly one main build"));
        }
        let hero_matches = validate_purchase_statistics(self, self.schema_version >= 10)?;
        self.validate_comparison_counts(current, &hero_matches)
    }

    fn validate_comparison_counts(
        &self,
        current: bool,
        hero_matches: &BTreeMap<u64, u64>,
    ) -> Result<()> {
        let main_counts = self
            .heroes
            .iter()
            .filter(|hero| hero.variant_id.is_none())
            .map(|hero| (hero.hero_id, hero.evaluation.observations))
            .collect::<BTreeMap<_, _>>();
        for hero in &self.heroes {
            if current {
                let matches = hero_matches[&hero.hero_id];
                if matches > self.cohort.player_matches / PLAYERS_PER_MATCH
                    || hero.evaluation.observations
                        > matches.saturating_mul(LANDMARKS_PER_HERO_MATCH)
                {
                    return Err(Error::new(format!(
                        "Build {} exceeds the available hero matches or evaluation states",
                        hero.path_id()
                    )));
                }
            }
            // Both evaluation counts bound the comparison. Tied matches can add states without support.
            let Some(contrast) = &hero.main_contrast else {
                continue;
            };
            match (current, contrast.support) {
                (false, None) => {}
                (true, Some(support))
                    if support.has_required_counts(
                        contrast.observations,
                        hero_matches[&hero.hero_id],
                    ) && contrast.observations <= hero.evaluation.observations
                        && contrast.observations <= main_counts[&hero.hero_id] => {}
                _ => {
                    return Err(Error::new(format!(
                        "Build {} has inconsistent comparison counts",
                        hero.path_id()
                    )));
                }
            }
        }
        Ok(())
    }
}

fn validate_purchase_targets(hero: &HeroBuild) -> Result<()> {
    let mut previous = 0;
    for item in &hero.core {
        let [lower, upper] = item.soul_window;
        match item.target_net_worth {
            None if [lower, upper] == [0, 0] => {}
            Some(target)
                if upper > 0
                    && (lower..=upper).contains(&target)
                    && target >= previous.max(item.cost) =>
            {
                previous = target;
            }
            _ => {
                return Err(Error::new(format!(
                    "Invalid CORE purchase target for {} on {}",
                    item.name, hero.hero_name
                )));
            }
        }
    }
    if hero.power_spike_net_worth
        != hero
            .key_item()
            .and_then(|item| item.target_net_worth)
            .unwrap_or(0)
    {
        return Err(Error::new(
            "The power spike must match the key item purchase target",
        ));
    }
    Ok(())
}

fn validate_purchase_statistics(
    catalog: &HeroBuildCatalog,
    required: bool,
) -> Result<BTreeMap<u64, u64>> {
    let mut hero_counts = BTreeMap::new();
    let mut item_counts = BTreeMap::new();
    for hero in &catalog.heroes {
        for item in hero.items() {
            let Some(statistics) = &item.statistics else {
                if required {
                    return Err(Error::new(
                        "Current builds require item purchase statistics",
                    ));
                }
                continue;
            };
            statistics.validate()?;
            if (statistics.buyer_matches == 0 && !hero.generic)
                || statistics.hero_matches > catalog.cohort.player_matches
                || hero_counts
                    .insert(hero.hero_id, statistics.hero_matches)
                    .is_some_and(|previous| previous != statistics.hero_matches)
                || item_counts
                    .insert((hero.hero_id, item.item_id), statistics)
                    .is_some_and(|previous| previous != statistics)
            {
                return Err(Error::new(
                    "Item purchase statistics disagree across the hero cohort",
                ));
            }
        }
    }
    Ok(hero_counts)
}

fn validate_hero(hero: &HeroBuild) -> Result<()> {
    validate_variant_id(hero.variant_id.as_deref())?;
    if !hero.ability_ids.is_empty() && !is_complete_ability_order(&hero.ability_ids) {
        return Err(Error::new(
            "A complete ability order requires four upgrades for each of four abilities",
        ));
    }
    if hero.generic
        && (hero.variant_id.is_some() || hero.evaluation.confidence != Confidence::Limited)
    {
        return Err(Error::new(
            "Generic builds require limited confidence and a main build identity",
        ));
    }
    if let Some(contrast) = &hero.main_contrast {
        if hero.variant_id.is_none() {
            return Err(Error::new(format!(
                "The main build for {} cannot have a contrast with itself",
                hero.hero_name
            )));
        }
        contrast.validate()?;
    }
    if let Some(focus) = &hero.ability_focus {
        focus.validate(hero)?;
    }
    let context = || format!("Build for {}", hero.hero_name);
    if hero.hero_id == 0 || hero.hero_name.trim().is_empty() || hero.core.is_empty() {
        return Err(Error::new(format!(
            "{} requires a hero and CORE items",
            context()
        )));
    }
    if hero.key_item().is_none() {
        return Err(Error::new(format!(
            "{} has a key item outside CORE",
            context()
        )));
    }
    for item in hero.items() {
        if let Some(target) = &item.imbue_target {
            target.validate()?;
            if !hero.ability_ids.contains(&target.ability_id) {
                return Err(Error::new(
                    "Item imbue target is absent from the hero ability order",
                ));
            }
        }
    }
    let mut items = BTreeSet::new();
    for item in hero.core.iter().chain(&hero.situational) {
        if !items.insert(item.item_id)
            || !(1..=4).contains(&item.tier)
            || !(0.0..=1.0).contains(&item.adoption)
            || !(0.0..=1.0).contains(&item.win_rate)
            || !item.effect.is_finite()
        {
            return Err(Error::new(format!(
                "{} has a repeated or invalid item",
                context()
            )));
        }
    }
    let evaluation = &hero.evaluation;
    if !evaluation.agreement_coefficient.is_finite()
        || !evaluation.standard_error.is_finite()
        || evaluation.standard_error < 0.0
        || Confidence::classify(evaluation.agreement_coefficient, evaluation.standard_error)
            != evaluation.confidence
    {
        return Err(Error::new(format!(
            "{} has an inconsistent evaluation",
            context()
        )));
    }
    Ok(())
}

/// Checks that each counter panel has tested evidence and distinct valid items outside CORE.
fn validate_counters(hero: &HeroBuild, targets: &BTreeSet<CounterTarget>) -> Result<()> {
    let mut panels = BTreeSet::new();
    for panel in &hero.counters {
        let mut items = BTreeSet::new();
        if !targets.contains(&panel.target)
            || !panels.insert(panel.target)
            || !(1..=MAXIMUM_COUNTER_ITEMS).contains(&panel.items.len())
            || panel.items.iter().any(|item| {
                !items.insert(item.item_id)
                    || hero.core.iter().any(|core| core.item_id == item.item_id)
                    || !(1..=4).contains(&item.tier)
                    || !(0.0..=1.0).contains(&item.adoption)
                    || !(0.0..=1.0).contains(&item.win_rate)
                    || !item.effect.is_finite()
            })
        {
            return Err(Error::new(format!(
                "Build for {} has an invalid counter panel",
                hero.hero_name
            )));
        }
    }
    Ok(())
}

/// A build path or variant has lowercase letters, digits, and hyphens.
#[must_use]
pub fn is_build_path(path: &str) -> bool {
    !path.is_empty()
        && path
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn validate_variant_id(variant: Option<&str>) -> Result<()> {
    if let Some(variant) = variant
        && (variant == "main" || variant.len() > 80 || !is_build_path(variant))
    {
        return Err(Error::new(
            "Build variant requires 1 to 80 lowercase letters, digits, or hyphens",
        ));
    }
    Ok(())
}
