use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use deadlock_data::{Error, RankRange, Result, integer, parse_timestamp, read_json, text};
use deadlock_guides::{
    BuildCohort, BuildEvaluation, BuildRules, BuildTagCatalog, CounterEvidence, HERO_BUILD_METHOD,
    HERO_BUILD_SCHEMA_VERSION, HeroBuild, HeroBuildCatalog, assign_build_focus, assign_build_tags,
};
use deadlock_input::{ApiOptions, DeadlockApi};

use crate::api_inputs::{AbilityRequest, ApiInputs, request_inputs};
use crate::build_assembly::AssembledBuild;
use crate::build_evaluation::{
    MatchInfluences, evaluate_build_with_matches, evaluate_contrast, shrink_evaluations,
};
use crate::build_variants::VariantSelection;
use crate::counter_items::{CounterGroups, estimate_counter_evidence, select_counter_panels};
use crate::hero_assembly::{AssemblyContext, DevelopmentBuilds, HeroAssembly};
use crate::item_effects::LandmarkState;
use crate::item_imbues::{ItemImbues, attach_item_imbues, load_item_imbues};
use crate::item_statistics::{HeroItemStatistics, attach_item_statistics, load_item_statistics};
use crate::landmarks::PHASES;
use crate::refresh_configuration::{ExtractionResources, RunPaths};
use crate::run_inputs::{load_assembly_inputs, open_run_database};
use crate::run_manifest::RunManifest;
use crate::run_study::RunStudy;
use crate::sources::{HEROES_FILE, ITEM_ASSETS_FILE, read_snapshot_patch};

/// Produces a main build and distinct supported variants for each active hero.
///
/// The test fold measures each build assembled from the other folds.
/// The installed build uses all folds, so it uses all available matches.
///
/// # Errors
/// Returns an error when the run, the analysis database, a model, or the API fails.
pub fn produce_hero_builds(
    paths: &RunPaths,
    resources: ExtractionResources,
    api_base_url: &str,
    rules: &BuildRules,
) -> Result<HeroBuildCatalog> {
    rules.validate()?;
    let selection = VariantSelection::from_rules(rules);
    let mut manifest = RunManifest::read(paths)?;
    let ranks = manifest.cohort.ranks()?;
    let as_of = parse_timestamp(&manifest.cohort.as_of)?;
    let patch = read_snapshot_patch(paths, as_of)?;
    let since = parse_timestamp(&manifest.cohort.since)?.max(patch.start_timestamp);
    manifest.bind_requests(api_base_url, *rules, since)?;
    let client_version = manifest.sources.client_version;
    let hero_assets = read_json(&paths.raw.join(HEROES_FILE))?;
    let heroes = read_hero_names(&hero_assets)?;
    let mut api = build_api(api_base_url, ranks, client_version, as_of)?;
    let mut api_inputs = ApiInputs::load(paths)?;
    let main_requests = heroes
        .keys()
        .map(|hero_id| (*hero_id, Vec::new()))
        .collect::<Vec<_>>();
    record_orders(
        paths,
        &mut manifest,
        &mut api,
        &mut api_inputs,
        &main_requests,
    )?;
    let (database, parameters) = open_run_database(paths, resources, ranks)?;
    let failed_development = record_development_orders(
        &mut manifest,
        paths,
        &database,
        &main_requests,
        (api_base_url, ranks, client_version),
        since,
    )?;
    let local = assemble_from_database(paths, database, &parameters, &heroes, selection)?;
    // A variant build needs the ability orders of the players who own its key item.
    let variant_requests = local
        .builds
        .iter()
        .map(ability_request)
        .filter(|(_, items)| !items.is_empty())
        .collect::<Vec<_>>();
    record_orders(
        paths,
        &mut manifest,
        &mut api,
        &mut api_inputs,
        &variant_requests,
    )?;
    let assets = read_json(&paths.raw.join(ITEM_ASSETS_FILE))?;
    let assets = assets
        .as_array()
        .ok_or_else(|| Error::new("Item assets must be an array"))?;
    api_inputs.validate_orders(assets);
    let tags = BuildTagCatalog::from_assets(api_inputs.build_tags()?)?;
    let builds = local
        .builds
        .into_iter()
        .map(|build| {
            let rows = api_inputs.ability_rows(&ability_request(&build));
            let mut build = build;
            assign_build_tags(&mut build, rows, assets, &tags)?;
            if build.key_ability_name.is_none() {
                build.key_ability_name =
                    Some(default_ability_name(build.hero_id, &hero_assets, assets)?);
            }
            attach_item_imbues(&mut build, &local.imbues, assets);
            attach_item_statistics(&mut build, &local.statistics)?;
            assign_build_focus(&mut build, assets)?;
            Ok(build)
        })
        .collect::<Result<Vec<_>>>()?;
    require_main_builds(&heroes, &builds)?;
    let catalog = HeroBuildCatalog {
        schema_version: HERO_BUILD_SCHEMA_VERSION,
        method: HERO_BUILD_METHOD.into(),
        rules: Some(*rules),
        client_version,
        patch,
        cohort: BuildCohort {
            minimum_badge: ranks.minimum.badge(),
            maximum_badge: ranks.maximum.badge(),
            since: manifest.cohort.since.clone(),
            as_of: manifest.cohort.as_of.clone(),
            player_matches: manifest.extraction()?.player_matches,
        },
        counter_evidence: local.counter_evidence,
        heroes: builds,
    };
    catalog.validate()?;
    if !manifest.completed {
        manifest.completed = true;
        manifest.write(paths)?;
    }
    report_failed_orders(&heroes, "main", &api_inputs.failed_heroes(&main_requests));
    report_failed_orders(
        &heroes,
        "variant",
        &api_inputs.failed_heroes(&variant_requests),
    );
    report_failed_orders(&heroes, "development", &failed_development);
    Ok(catalog)
}

fn record_orders(
    paths: &RunPaths,
    manifest: &mut RunManifest,
    api: &mut DeadlockApi,
    inputs: &mut ApiInputs,
    requests: &[AbilityRequest],
) -> Result<()> {
    let missing = inputs.missing_requests(requests, manifest.completed);
    let needs_tags = !inputs.has_build_tags();
    if needs_tags || !missing.is_empty() {
        require_incomplete(manifest)?;
        inputs.record(request_inputs(
            api,
            needs_tags,
            &missing,
            manifest.ability_start,
        )?);
        inputs.save(paths)?;
        manifest.checkpoint(paths, crate::api_inputs::API_INPUTS_FILE)?;
    }
    Ok(())
}

fn report_failed_orders(heroes: &BTreeMap<u64, String>, group: &str, failures: &BTreeSet<u64>) {
    if !failures.is_empty() {
        let names = failures
            .iter()
            .filter_map(|id| heroes.get(id).map(String::as_str))
            .collect::<Vec<_>>();
        eprintln!(
            "The analysis omitted {group} ability data for {} because requests failed.",
            names.join(", ")
        );
    }
}

fn require_main_builds(heroes: &BTreeMap<u64, String>, builds: &[HeroBuild]) -> Result<()> {
    let missing = heroes
        .iter()
        .filter(|(hero_id, _)| {
            !builds
                .iter()
                .any(|build| build.hero_id == **hero_id && build.variant_id.is_none())
        })
        .map(|(_, name)| name.as_str())
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(Error::new(format!(
            "The catalog has no main build for {}",
            missing.join(", ")
        )));
    }
    Ok(())
}

fn require_incomplete(manifest: &RunManifest) -> Result<()> {
    if manifest.completed {
        return Err(Error::new(
            "The completed run lacks a request. Use a new --run-id",
        ));
    }
    Ok(())
}

fn record_development_orders(
    manifest: &mut RunManifest,
    paths: &RunPaths,
    database: &crate::database::AnalysisDatabase,
    main_requests: &[AbilityRequest],
    api_options: (&str, RankRange, u64),
    since: i64,
) -> Result<BTreeSet<u64>> {
    let end = database.count(
        "SELECT floor(development_end)::BIGINT FROM split_boundaries",
        &crate::database::Parameters::new(),
    )?;
    let cutoff = i64::try_from(end)?;
    if manifest
        .development_end
        .is_some_and(|saved| saved != cutoff)
    {
        return Err(Error::new(
            "The development cutoff changed. Use a new --run-id",
        ));
    }
    manifest.development_end = Some(cutoff);
    let input_file = paths.raw.join(crate::api_inputs::DEVELOPMENT_INPUTS_FILE);
    let mut development = ApiInputs::read(&input_file)?;
    let missing = development.missing_requests(main_requests, manifest.completed);
    if !missing.is_empty() && cutoff >= since {
        require_incomplete(manifest)?;
        let (url, ranks, version) = api_options;
        let mut api = build_api(url, ranks, version, i64::try_from(end)?)?;
        development.record(request_inputs(&mut api, false, &missing, since)?);
        development.write(&input_file)?;
        manifest.checkpoint(paths, crate::api_inputs::DEVELOPMENT_INPUTS_FILE)?;
    } else if !input_file.is_file() {
        require_incomplete(manifest)?;
        development.write(&input_file)?;
        manifest.checkpoint(paths, crate::api_inputs::DEVELOPMENT_INPUTS_FILE)?;
    }
    Ok(development.failed_heroes(main_requests))
}

/// Returns the ability order request of a build. Only a variant build filters by its key item.
fn ability_request(build: &HeroBuild) -> AbilityRequest {
    let items = build
        .variant_id
        .as_ref()
        .map_or_else(Vec::new, |_| vec![build.key_item_id]);
    (build.hero_id, items)
}

/// The builds, the counter evidence, and the item data from the extracted matches.
struct LocalBuilds {
    builds: Vec<HeroBuild>,
    counter_evidence: Vec<CounterEvidence>,
    imbues: ItemImbues,
    statistics: HeroItemStatistics,
}

/// Reads the extracted matches and assembles the builds of each hero.
fn assemble_from_database(
    paths: &RunPaths,
    database: crate::database::AnalysisDatabase,
    parameters: &crate::database::Parameters,
    heroes: &BTreeMap<u64, String>,
    selection: VariantSelection,
) -> Result<LocalBuilds> {
    let inputs = load_assembly_inputs(&database, parameters, paths)?;
    let imbues = load_item_imbues(&database, parameters)?;
    let statistics = load_item_statistics(&database, parameters)?;
    drop(database);
    let study = RunStudy::from_inputs(inputs);
    let (builds, counter_evidence) = assemble_hero_builds(&study, heroes, selection)?;
    Ok(LocalBuilds {
        builds,
        counter_evidence,
        imbues,
        statistics,
    })
}

/// Assembles the builds of each hero and adds counter panels for groups that pass the run test.
fn assemble_hero_builds(
    study: &RunStudy,
    heroes: &BTreeMap<u64, String>,
    selection: VariantSelection,
) -> Result<(Vec<HeroBuild>, Vec<CounterEvidence>)> {
    let states = study.states();
    let catalog = study.catalog();
    let medians = study.medians();
    let development_effects = study.development_effects()?;
    let context = AssemblyContext {
        effects: development_effects,
        development_effects,
        catalog,
        medians: study.development_medians(),
        development_medians: study.development_medians(),
        selection,
    };
    let mut tested = assemble_all_heroes(heroes, states, &context)?;
    for variants in [false, true] {
        let mut pool = tested
            .iter_mut()
            .flat_map(|hero| hero.estimates.iter_mut())
            .filter(|(item, _)| item.is_some() == variants)
            .map(|(_, estimate)| (&mut estimate.evaluation, &estimate.influences))
            .collect::<Vec<_>>();
        shrink_evaluations(&mut pool);
    }
    let effects = study.all_effects()?;
    let production = AssemblyContext {
        effects,
        medians,
        ..context
    };
    let mut builds = Vec::new();
    for hero in tested {
        let name = heroes
            .get(&hero.hero_id)
            .ok_or_else(|| Error::new("Missing hero name"))?;
        builds.extend(refit_hero(hero, name, states, &production)?);
    }
    builds.retain(|build| {
        let Some(contrast) = build.main_contrast.as_ref().filter(|contrast| contrast.is_worse())
        else {
            return true;
        };
        eprintln!(
            "Removed an additional build for {}: item {} (tests worse than the main build, z={:.1})",
            build.hero_name,
            build.key_item_id,
            contrast.z()
        );
        false
    });
    eprintln!("Testing counter item groups");
    let groups = CounterGroups::from_catalog(catalog);
    let all = states.iter().collect::<Vec<_>>();
    let evidence = estimate_counter_evidence(&all, catalog, &groups)?;
    for build in &mut builds {
        build.counters =
            select_counter_panels(build, effects, catalog, medians, &groups, &evidence);
    }
    Ok((builds, evidence))
}

struct TestedBuild {
    evaluation: BuildEvaluation,
    contrast: Option<deadlock_guides::BuildContrast>,
    influences: MatchInfluences,
}

struct TestedHero {
    hero_id: u64,
    selected: DevelopmentBuilds,
    estimates: BTreeMap<Option<u64>, TestedBuild>,
}

fn assemble_all_heroes(
    heroes: &BTreeMap<u64, String>,
    states: &[LandmarkState],
    context: &AssemblyContext<'_>,
) -> Result<Vec<TestedHero>> {
    let heroes = heroes.iter().collect::<Vec<_>>();
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(heroes.len())
        .max(1);
    let next = AtomicUsize::new(0);
    let mut results = std::thread::scope(|scope| {
        let handles = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some((hero_id, hero_name)) = heroes.get(index) else {
                            break;
                        };
                        done.push((index, assemble_hero(**hero_id, hero_name, states, context)));
                    }
                    done
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .map_err(|_| Error::new("Hero build assembly stopped unexpectedly"))
            })
            .collect::<Result<Vec<_>>>()
    })?
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

fn assemble_hero(
    hero_id: u64,
    hero_name: &str,
    states: &[LandmarkState],
    context: &AssemblyContext<'_>,
) -> Result<TestedHero> {
    let all = states
        .iter()
        .filter(|state| state.hero_id == hero_id)
        .collect::<Vec<_>>();
    let test = all
        .iter()
        .copied()
        .filter(|state| state.is_test())
        .collect::<Vec<_>>();
    let selected = DevelopmentBuilds::select(hero_id, &all, context)
        .map_err(|error| error.context(format!("Cannot build {hero_name}")))?;
    let catalog = context.catalog;
    let mut estimates = BTreeMap::new();
    let empty = BTreeMap::new();
    let main = selected
        .main
        .as_ref()
        .map_or(&empty, |build| &build.phase_sets);
    let (evaluation, influences) = evaluate_build_with_matches(&test, main, catalog)?;
    estimates.insert(
        None,
        TestedBuild {
            evaluation,
            influences,
            contrast: None,
        },
    );
    for variant in &selected.variants {
        let (evaluation, influences) =
            evaluate_build_with_matches(&test, &variant.build.phase_sets, catalog)?;
        let contrast = evaluate_contrast(&test, main, &variant.build.phase_sets, catalog)?;
        estimates.insert(
            Some(variant.build.key_item_id),
            TestedBuild {
                evaluation,
                contrast,
                influences,
            },
        );
    }
    Ok(TestedHero {
        hero_id,
        selected,
        estimates,
    })
}

fn refit_hero(
    tested: TestedHero,
    name: &str,
    states: &[LandmarkState],
    context: &AssemblyContext<'_>,
) -> Result<Vec<HeroBuild>> {
    let TestedHero {
        hero_id,
        selected,
        mut estimates,
    } = tested;
    let all = states
        .iter()
        .filter(|state| state.hero_id == hero_id)
        .collect::<Vec<_>>();
    let assembly = HeroAssembly::refit(hero_id, &all, context, selected)?;
    for (item, gate) in &assembly.dropped {
        eprintln!(
            "Removed an additional build for {name}. Item {item} failed the {} check.",
            gate.name()
        );
    }
    let observations = PHASES
        .iter()
        .filter_map(|phase| context.effects.get(&(hero_id, *phase)))
        .map(|phase| phase.observations)
        .max()
        .unwrap_or(0);
    let missing = || Error::new("Missing development evaluation");
    let mut main = create_hero_build(
        hero_id,
        name,
        assembly.main,
        estimates.remove(&None).ok_or_else(missing)?.evaluation,
        observations,
        None,
    )?;
    main.generic = assembly.generic;
    let mut builds = vec![main];
    for variant in assembly.variants {
        let item = variant.build.key_item_id;
        let result = estimates.remove(&Some(item)).ok_or_else(missing)?;
        let mut build = create_hero_build(
            hero_id,
            name,
            variant.build,
            result.evaluation,
            variant.owners,
            Some(format!("item-{item}")),
        )?;
        build.main_contrast = result.contrast;
        builds.push(build);
    }
    eprintln!("Selected {} builds for {name}", builds.len());
    Ok(builds)
}

fn create_hero_build(
    hero_id: u64,
    hero_name: &str,
    build: AssembledBuild,
    evaluation: BuildEvaluation,
    observations: usize,
    variant_id: Option<String>,
) -> Result<HeroBuild> {
    Ok(HeroBuild {
        generic: false,
        hero_id,
        hero_name: hero_name.into(),
        variant_id,
        power_spike_net_worth: build
            .core
            .iter()
            .find(|item| item.item_id == build.key_item_id)
            .and_then(|item| item.target_net_worth)
            .unwrap_or(0),
        title: String::new(),
        tag_ids: [0; 3],
        key_ability_name: None,
        ability_focus: None,
        core: build.core,
        situational: build.situational,
        key_item_id: build.key_item_id,
        ability_ids: Vec::new(),
        ability_matches: 0,
        evaluation,
        observations: u64::try_from(observations)?,
        counters: Vec::new(),
        main_contrast: None,
    })
}

fn build_api(
    api_base_url: &str,
    ranks: RankRange,
    client_version: u64,
    as_of: i64,
) -> Result<DeadlockApi> {
    DeadlockApi::new(ApiOptions {
        base_url: api_base_url.into(),
        rank_range: ranks,
        client_version: Some(client_version),
        as_of_timestamp: as_of,
    })
}

/// Uses the hero's first signature ability when no observed order identifies a key ability.
fn default_ability_name(
    id: u64,
    heroes: &serde_json::Value,
    assets: &[serde_json::Value],
) -> Result<String> {
    let missing = || Error::new(format!("Missing first signature ability for hero {id}"));
    let signature = deadlock_data::array(heroes)?
        .iter()
        .find(|hero| hero["id"].as_u64() == Some(id))
        .and_then(|hero| hero["items"]["signature1"].as_str())
        .ok_or_else(missing)?;
    assets
        .iter()
        .find(|asset| asset["type"] == "ability" && asset["class_name"] == signature)
        .and_then(|asset| asset["name"].as_str())
        .filter(|name| !name.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(missing)
}

fn read_hero_names(document: &serde_json::Value) -> Result<BTreeMap<u64, String>> {
    let rows = document
        .as_array()
        .ok_or_else(|| Error::new("Hero assets must be an array"))?;
    // Source capture keeps only the active heroes, so every row is a hero to build.
    let mut heroes = BTreeMap::new();
    for row in rows {
        heroes.insert(integer(row, "id")?, text(row, "name")?.to_owned());
    }
    if heroes.is_empty() {
        return Err(Error::new("Hero assets contain no active heroes"));
    }
    Ok(heroes)
}
