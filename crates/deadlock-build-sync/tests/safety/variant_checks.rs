use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use deadlock_build_sync::{CATALOG_FILE, write_build_artifacts};
use deadlock_data::{Error, Result, fingerprint};
use deadlock_guides::{
    BuildContrast, BuildRules, HERO_BUILD_METHOD, HERO_BUILD_SCHEMA_VERSION, HeroBuildCatalog,
    ItemStatistics, build_hero_presentation,
};
use deadlock_steam::{
    BuildIdentity, BuildKey, CacheLocation, CacheUpdate, CacheUpdateRequest, ManagedBuild,
    ProcessInspection, SteamCache, compare_managed_builds, encode_kv3, install_cache_update,
    prepare_cache_update, read_cache,
};

use super::reference_data::{create_cache, create_snapshot};

struct StoppedProcesses;

impl ProcessInspection for StoppedProcesses {
    fn require_stopped(&self) -> Result<()> {
        Ok(())
    }
}

#[test]
fn check_build_variants() -> Result<()> {
    let catalog = create_variant_catalog()?;
    check_duplicate_paths(&catalog)?;
    check_build_contrasts(&catalog)?;
    check_counter_imbues(&catalog)?;
    check_variant_exports(&catalog)?;
    check_variant_installation(&catalog)
}

fn create_variant_catalog() -> Result<HeroBuildCatalog> {
    let reference = include_str!("../../../../tests/fixtures/imbue-catalog.json");
    let mut catalog: HeroBuildCatalog = serde_json::from_str(reference)?;
    catalog.validate()?;
    if catalog.heroes[0].path_id() != "1-main"
        || serde_json::to_value(&catalog)? != serde_json::from_str::<serde_json::Value>(reference)?
    {
        return Err(Error::new(
            "Schema 5 compatibility changed the build identity or fingerprint",
        ));
    }
    catalog.schema_version = HERO_BUILD_SCHEMA_VERSION;
    catalog.cohort.player_matches = 1200;
    catalog.method = HERO_BUILD_METHOD.into();
    catalog.rules = Some(BuildRules::default());
    for build in &mut catalog.heroes {
        build.evaluation.observations = 200;
        for item in build.core.iter_mut().chain(&mut build.situational) {
            item.statistics = Some(ItemStatistics {
                hero_matches: 100,
                buyer_matches: 40,
                buyer_wins: 21,
            });
        }
    }
    let mut second = catalog.heroes[0].clone();
    second.variant_id = Some("ability-102".into());
    second.title = "Second ability build".into();
    std::mem::swap(&mut second.core[0], &mut second.situational[0]);
    second.key_item_id = second.core[0].item_id;
    second.tag_ids[1] = second.key_item_id;
    let mut third = catalog.heroes[0].clone();
    third.variant_id = Some("early-item-16".into());
    third.title = "Early item build".into();
    third.core.reverse();
    catalog.heroes.extend([second, third]);
    for build in &mut catalog.heroes {
        build.core.sort_by_key(|item| item.median_net_worth);
        for item in &mut build.core {
            item.target_net_worth = Some(item.median_net_worth);
        }
        build.power_spike_net_worth = build
            .key_item()
            .and_then(|item| item.target_net_worth)
            .unwrap_or(0);
    }
    catalog.validate()?;
    Ok(catalog)
}

fn check_duplicate_paths(catalog: &HeroBuildCatalog) -> Result<()> {
    for variant in [None, Some("main"), Some("ability-102")] {
        let mut invalid = catalog.clone();
        invalid.heroes[2].variant_id = variant.map(str::to_owned);
        if invalid.validate().is_ok() {
            return Err(Error::new(
                "Catalog accepted a duplicate hero and build path pair",
            ));
        }
    }
    for variant in [
        "",
        "../outside",
        "MixedCase",
        "two words",
        "line\nbreak",
        &"a".repeat(81),
    ] {
        let mut invalid = catalog.clone();
        invalid.heroes[1].variant_id = Some(variant.into());
        if invalid.validate().is_ok() {
            return Err(Error::new("Catalog accepted an invalid variant identity"));
        }
    }
    let mut old_schema = catalog.clone();
    old_schema.schema_version = 5;
    if old_schema.validate().is_ok() {
        return Err(Error::new("Schema 5 accepted variant identifiers"));
    }
    let mut empty = catalog.clone();
    empty.heroes.clear();
    if empty.validate().is_ok() {
        return Err(Error::new("Catalog accepted an empty hero list"));
    }
    let mut other_hero = catalog.clone();
    let mut build = catalog.heroes[1].clone();
    build.hero_id = 2;
    build.hero_name = "Second hero".into();
    other_hero.heroes.push(build);
    assert!(other_hero.validate().is_err());
    let mut main = other_hero.heroes[0].clone();
    main.hero_id = 2;
    main.hero_name = "Second hero".into();
    other_hero.heroes.push(main);
    other_hero.validate()
}

/// Checks the BEST mark and the validation of the contrast with the main build (E41).
fn check_build_contrasts(catalog: &HeroBuildCatalog) -> Result<()> {
    if !catalog.heroes[0].is_best(catalog)
        || catalog.heroes[1..]
            .iter()
            .any(|build| build.is_best(catalog))
    {
        return Err(Error::new(
            "Without a better contrast, the main build is not the only BEST build",
        ));
    }
    let presentation =
        build_hero_presentation(&catalog.heroes[0], catalog, "snapshot", "Reference")?;
    // The title carries the BEST mark. A main build has no line against itself.
    if !presentation.content().name.contains("BEST ")
        || presentation.content().description.contains("BEST")
        || presentation.content().description.contains("VS MAIN BUILD")
    {
        return Err(Error::new(
            "The Steam build omitted the BEST title or repeated it",
        ));
    }
    let contrast = |coefficient| {
        Some(BuildContrast {
            coefficient,
            standard_error: 0.1,
            observations: 200,
            support: Some(deadlock_guides::ContrastSupport {
                main_matches: 20,
                variant_matches: 20,
            }),
        })
    };
    let mut better = catalog.clone();
    better.heroes[2].main_contrast = contrast(0.3);
    better.validate()?;
    check_contrast_support(&better)?;
    check_comparison_counts(&better)?;
    check_win_rate_differences(&better)?;
    if better.heroes[0].is_best(&better) || !better.heroes[2].is_best(&better) {
        return Err(Error::new(
            "An additional build that tests better did not become the BEST build",
        ));
    }
    let presentation =
        build_hero_presentation(&better.heroes[2], &better, "snapshot", "Reference")?;
    if !presentation
        .content()
        .description
        .contains("WIN RATE VS MAIN BUILD: +7.4 pts, z=3.0\n")
    {
        return Err(Error::new(
            "The Steam build omitted its win rate against the main build",
        ));
    }
    for (index, coefficient) in [(0, 0.3), (2, -0.3)] {
        let mut invalid = catalog.clone();
        invalid.heroes[index].main_contrast = contrast(coefficient);
        if invalid.validate().is_ok() {
            return Err(Error::new(
                "Catalog accepted a main build contrast or a build that tests worse than the main build",
            ));
        }
    }
    let mut without_rules = catalog.clone();
    without_rules.rules = None;
    if without_rules.validate().is_ok() {
        return Err(Error::new(
            "A current catalog without selection rules passed validation",
        ));
    }
    Ok(())
}

fn check_comparison_counts(catalog: &HeroBuildCatalog) -> Result<()> {
    for (main, variant) in [(0, 0), (199, 200), (200, 199)] {
        let mut invalid = catalog.clone();
        invalid.heroes[0].evaluation.observations = main;
        invalid.heroes[2].evaluation.observations = variant;
        assert!(invalid.validate().is_err());
    }
    let mut excessive = catalog.clone();
    let support = excessive.heroes[2]
        .main_contrast
        .as_mut()
        .and_then(|contrast| contrast.support.as_mut())
        .ok_or_else(|| Error::new("Missing comparison support"))?;
    support.variant_matches = 81;
    assert!(excessive.validate().is_err());
    let mut missing_match = catalog.clone();
    missing_match.cohort.player_matches = 1199;
    assert!(missing_match.validate().is_err());

    // The 40 matches with a net preference do not include the 60 tied matches.
    let mut tied = catalog.clone();
    for build in &mut tied.heroes {
        build.evaluation.observations = 500;
    }
    tied.heroes[2]
        .main_contrast
        .as_mut()
        .ok_or_else(|| Error::new("Missing comparison"))?
        .observations = 500;
    tied.validate()?;
    for index in 0..3 {
        let mut invalid = tied.clone();
        invalid.heroes[index].evaluation.observations += 1;
        assert!(invalid.validate().is_err());
    }
    let mut reordered = catalog.clone();
    reordered.heroes.reverse();
    reordered.validate()
}

fn check_win_rate_differences(catalog: &HeroBuildCatalog) -> Result<()> {
    let previous = catalog.render_legacy_build_markdown(&catalog.heroes[2])?;
    assert!(previous.contains("about +7.5 percentage points"));
    assert!(previous.contains("Agreement coefficient +0.00 ± 0.00"));
    for (coefficient, expected) in [(5.635_978, "+49.6"), (-5.635_978, "-49.6")] {
        let mut changed = catalog.clone();
        let build = &mut changed.heroes[2];
        let contrast = build
            .main_contrast
            .as_mut()
            .ok_or_else(|| Error::new("Missing comparison"))?;
        contrast.coefficient = coefficient;
        contrast.standard_error = 4.0;
        build.evaluation.agreement_coefficient = coefficient;
        build.evaluation.standard_error = 4.0;
        build.evaluation.confidence = deadlock_guides::Confidence::classify(coefficient, 4.0);
        changed.validate()?;
        let variant = &changed.heroes[2];
        let presentation = build_hero_presentation(variant, &changed, "snapshot", "Reference")?;
        let description = &presentation.content().description;
        assert!(description.contains(&format!("WIN RATE VS MAIN BUILD: {expected} pts")));
        assert!(description.contains(&format!("WIN RATE VS NO CORE: {expected} pts")));
        let markdown = deadlock_guides::render_build_markdown(variant, &changed)?;
        assert!(markdown.contains(&format!("about {expected} percentage points")));
        assert!(markdown.contains(&format!("about {expected} points")));
        assert!(markdown.contains("50% baseline"));
    }
    Ok(())
}

fn check_counter_imbues(catalog: &HeroBuildCatalog) -> Result<()> {
    use deadlock_guides::{
        CounterEvidence, CounterPanel, CounterPhase, CounterTarget, ImbueTarget,
    };

    let mut catalog = catalog.clone();
    let target = CounterTarget::Weapon;
    catalog.counter_evidence.push(CounterEvidence {
        target,
        phases: vec![CounterPhase {
            phase_s: 1200,
            coefficient: 0.1,
            standard_error: 0.1,
            observations: 100,
        }],
    });
    let items = catalog.heroes[0].situational.clone();
    catalog.heroes[0]
        .counters
        .push(CounterPanel { target, items });
    catalog.validate()?;
    for (ability_id, matches) in [(99_001, 20), (102, 0)] {
        catalog.heroes[0].counters[0].items[0].imbue_target = Some(ImbueTarget {
            ability_id,
            matches,
            observations: 20,
        });
        assert!(catalog.validate().is_err());
    }
    Ok(())
}

fn check_contrast_support(catalog: &HeroBuildCatalog) -> Result<()> {
    let mut document = serde_json::to_value(catalog)?;
    document["heroes"][2]["main_contrast"]["support"]["main_matches"] = 19.into();
    assert!(
        serde_json::from_value::<HeroBuildCatalog>(document.clone())?
            .validate()
            .is_err()
    );
    document["heroes"][2]["main_contrast"]
        .as_object_mut()
        .ok_or_else(|| Error::new("Missing comparison"))?
        .remove("support");
    document["schema_version"] = 12.into();
    document["cohort"]["player_matches"] = 100.into();
    document["method"] = "purchase-windows-v1".into();
    let legacy: HeroBuildCatalog = serde_json::from_value(document.clone())?;
    legacy.validate()?;
    assert_eq!(serde_json::to_value(&legacy)?, document);
    assert!(legacy.heroes[0].is_best(&legacy));
    let variant = &legacy.heroes[2];
    let presentation = build_hero_presentation(variant, &legacy, "snapshot", "Reference")?;
    assert!(
        presentation
            .content()
            .description
            .contains("Comparison unavailable")
    );
    let markdown = deadlock_guides::render_build_markdown(variant, &legacy)?;
    assert!(markdown.contains("Comparison unavailable"));
    assert!(!markdown.contains("Contrast with the main build"));
    let previous = legacy.render_legacy_build_markdown(variant)?;
    assert!(previous.starts_with("# BEST Early item build"));
    assert!(previous.contains("about +7.5 percentage points"));
    assert!(
        legacy
            .render_legacy_build_markdown(&legacy.heroes[1])?
            .contains("too few test matches")
    );
    Ok(())
}

fn check_variant_exports(catalog: &HeroBuildCatalog) -> Result<()> {
    let root = tempfile::tempdir()?;
    let directory = root.path().join("artifacts");
    write_build_artifacts(&directory, catalog)?;
    if HeroBuildCatalog::read(&directory.join(CATALOG_FILE))? != *catalog {
        return Err(Error::new("Catalog serialization changed build variants"));
    }
    let markdown = fs::read_to_string(directory.join("builds/reference-hero.md"))?;
    if !markdown.contains("52.5% (21/40) | 40.0% (40/100)") {
        return Err(Error::new(
            "Markdown export omitted item purchase rates or counts",
        ));
    }
    let titles = markdown
        .lines()
        .filter_map(|line| line.strip_prefix("# "))
        .collect::<Vec<_>>();
    if titles
        != [
            "BEST Reference build",
            "Second ability build",
            "Early item build",
        ]
    {
        return Err(Error::new("Markdown export lost a build variant"));
    }
    Ok(())
}

fn prepare_variants(original: &SteamCache, catalog: &HeroBuildCatalog) -> Result<CacheUpdate> {
    catalog.validate()?;
    let snapshot = create_snapshot();
    let builds = catalog
        .heroes
        .iter()
        .map(|build| {
            ManagedBuild::new(
                build_hero_presentation(build, catalog, &snapshot.snapshot_id, "Reference")?,
                BuildIdentity {
                    snapshot_id: snapshot.snapshot_id.clone(),
                    build_fingerprint: fingerprint(&serde_json::to_value(build)?)?,
                },
            )
        })
        .collect::<Result<Vec<_>>>()?;
    prepare_cache_update(
        original,
        &CacheUpdateRequest {
            builds: &builds,
            account_id: 7,
            timestamp: 1,
            snapshot: &snapshot,
            expected_hero_ids: &BTreeSet::from([1]),
        },
    )
}

fn check_variant_installation(catalog: &HeroBuildCatalog) -> Result<()> {
    let root = tempfile::tempdir()?;
    let location = CacheLocation {
        account_id: 7,
        cache_path: root.path().join("cache.kv3"),
        app_directory: root.path().join("app"),
    };
    fs::write(
        &location.cache_path,
        encode_kv3(&create_cache(&create_snapshot())?)?,
    )?;
    let original = read_cache(&location.cache_path)?;
    let directory = root.path().join("artifacts");
    let generate = || -> Result<HeroBuildCatalog> {
        write_build_artifacts(&directory, catalog)?;
        HeroBuildCatalog::read(&directory.join(CATALOG_FILE))
    };
    let first = generate()?;
    let update = prepare_variants(&original, &first)?;
    if update.created() != 3 || update.build_ids().values().collect::<BTreeSet<_>>().len() != 3 {
        return Err(Error::new(
            "Steam did not allocate three distinct build IDs for one hero",
        ));
    }
    let state = root.path().join("state");
    let result = install_cache_update(&location, &update, &state, &StoppedProcesses)?;
    let backup = result
        .backup_directory
        .ok_or_else(|| Error::new("Variant installation has no backup"))?;
    if fs::read(backup.join("cached_hero_builds.kv3"))? != original.bytes() {
        return Err(Error::new(
            "Variant installation backup changed the original cache",
        ));
    }
    let installed = read_cache(&location.cache_path)?;
    check_variant_comparison(&installed, catalog)?;
    let second = generate()?;
    assert_eq!(first, second);
    let repeated = prepare_variants(&installed, &second)?;
    let result = install_cache_update(&location, &repeated, &state, &StoppedProcesses)?;
    if result.changed
        || result.backup_directory.is_some()
        || read_cache(&location.cache_path)?.bytes() != installed.bytes()
    {
        return Err(Error::new(
            "Repeated variant installation changed the cache",
        ));
    }
    check_variant_updates(&installed, catalog, update.build_ids())
}

fn check_variant_comparison(installed: &SteamCache, catalog: &HeroBuildCatalog) -> Result<()> {
    let snapshot = create_snapshot();
    let mut expected = catalog
        .heroes
        .iter()
        .map(|build| {
            Ok((
                BuildKey {
                    hero_id: build.hero_id,
                    path_id: build.path_id(),
                },
                build_hero_presentation(build, catalog, &snapshot.snapshot_id, "Reference")?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    if !compare_managed_builds(installed, 7, &expected)?.is_current {
        return Err(Error::new(
            "Installed variants do not match the complete catalog",
        ));
    }
    if expected
        .remove(&BuildKey {
            hero_id: 1,
            path_id: "1-ability-102".into(),
        })
        .is_some()
        && compare_managed_builds(installed, 7, &expected)?.is_current
    {
        return Err(Error::new(
            "Steam comparison ignored an extra build variant",
        ));
    }
    Ok(())
}

fn check_variant_updates(
    installed: &SteamCache,
    catalog: &HeroBuildCatalog,
    identifiers: &BTreeMap<BuildKey, u64>,
) -> Result<()> {
    let mut renamed = catalog.clone();
    renamed.heroes.reverse();
    renamed.heroes[0].title = "Changed title".into();
    let update = prepare_variants(installed, &renamed)?;
    if update.build_ids() != identifiers || update.created() != 0 || update.updated() != 1 {
        return Err(Error::new(
            "Title or catalog order changed a variant build ID",
        ));
    }
    let mut remaining = catalog.clone();
    remaining.heroes.remove(1);
    let update = prepare_variants(installed, &remaining)?;
    if update.removed() != 1
        || update.created() != 0
        || update.updated() != 0
        || update
            .build_ids()
            .iter()
            .any(|(key, id)| identifiers.get(key) != Some(id))
    {
        return Err(Error::new("Removing one variant changed another variant"));
    }
    check_variant_comparison(update.replacement(), &remaining)
}
