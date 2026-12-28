# Changelog

This file records notable project changes.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
The project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

Put the original Steam cache back after a failed installation. If the recovery also fails, the error names the cache and the backup to check.
Specify the seven golden paths as state machines in `specs`. A model checker, an end-to-end test, and a hostile input test verify each path.
Enforce the four decision records in `docs/adr` with the guard and drift lock checks.

### Fixed

Do not create a run directory when a resume names a run that does not exist.
Do not start a new trace for `trace-summary`, because a new trace can remove an old one.
Refuse an artifact recovery journal with an unknown field, and an API address with a fragment.
Accept a space between the date and the time of a timestamp.
Start local build IDs at 2. Deadlock removed the build with local ID 1 after two installations.
Make the team spirit share identical in each run. The last bits depended on the thread order.
State that no installation backup exists when a restore has no backup directory.

### Changed

Read each player one time for all landmark states, in eight ranges of matches at the same time.
Count item pairs, fit the global models, and summarize the heroes with up to 16 tasks. The number of tasks does not change the result.
Start each global model from a sample of the rows, and keep only one counter model in memory.
Send up to eight ability order requests at the same time. The request rate is unchanged.
Read up to 48 match files at the same time, and print the progress of the download.
Read the match data from the Vortex files that `v2/manifest.json` lists. The data provider removed the DuckLake catalog on 2026-12-20.
Show the observed win rate of similar CORE purchases in each title. The description gives the wins and the matches.
Mark the recommended build of each hero with a star `★` in place of `BEST`. The only build of a hero also has the star.
Compare the purchases from public builds with the generated builds of each hero on held-out matches. A winner becomes an additional build with the identifier `community-BUILD_ID`.
Write each decision to `raw/community-comparison.json`. The run keeps the generated builds when the public index is unavailable.
The match cache stores the selected build of each player, so the next run downloads the cache again.
Use catalog schema 14 with method `purchase-windows-v3`. Schema 13 and earlier catalogs remain readable. Installed builds need a new `sync`.

Rewrite the command, the analysis, the Steam cache code, and the research program in Blood 0.0.20. The options, the file formats, the exit codes, and the build method stay the same.
Use the libcurl system library and its certificate store for HTTPS requests. The texts of connection errors differ from version 0.2.0.
Build DuckDB 2.0.0 from a pinned source archive with `blood run deadlock.checks.main -- build-duckdb`.
Call libcurl and DuckDB from Blood. The repository has no C files.
Replace the shell scripts with the Blood program `deadlock.checks`. Only `scripts/install_blood.sh` remains.

Test each additional build against the main build of its hero on held-out matches. Remove an additional build that tests worse, with a contrast z of −2 or less (E39, E41).
Mark the BEST build of a hero with several builds. Its Steam title starts with `BEST`.
Show only stat lines in the Steam description: `WIN RATE VS NO CORE`, `WIN RATE VS MAIN BUILD` for an additional build, `POWER SPIKE`, `CONFIDENCE`, and `DATA`. The usage instructions, the item rate note, the ability order sentence, and the focus sentence are removed. The title states the focus, and the ability panel states the order. The Markdown file keeps the full sentences.
State the approximate win rate difference of players with each build, at equal net worth, in its description and Markdown file. It is an association from the held-out test.
Use one distinct expensive item as the default of `--variant-distinct-items` (E40), on one patch at the owner's request. On 18 days of matches, the builds increased from 54 to 76 for 42 heroes. The next patch must repeat E40.
Use catalog schema 10 with method `item-effect-contrasts-v1`. It always records `rules` and adds `main_contrast` to tested additional builds. Schema 9 and earlier catalogs remain readable. Installed builds need a new `sync`.
Assemble the heroes and fit the two counter phases on several threads. A resumed build of 18 days of matches took about 40 seconds instead of 60 seconds.

Make up to two additional builds for each hero from distinct item combinations with sufficient match support.
Each additional build has the variant identifier `item-ITEM_ID` and its own held-out test.
Its ability order uses the matches of players who own its key item.
Add the VS WEAPON, VS SPIRIT, and VS SUSTAIN counter panels from the mid game.
Each run repeats the counter test and removes a panel when the run contradicts it.
Use ridge penalties of 200 and 300 instead of 5 and 100. Held-out log loss selected them on three patches.
Score items with an effect scale of 0.025 and a 3% adoption floor.
Pool the confidence test with comparable builds of all heroes, with errors clustered by match.
Show the item win rate and the pick rate of first purchases, with their counts.
Estimate item effects only at the three phase times: 9, 20, and 30 minutes.
Use catalog schema 8 with method `item-effect-counters-v1`. Schema 7 and earlier catalogs remain readable.
Installed builds need a new `sync`.
Store the item slot in the extracted item assets. Runs from 0.2.0 cannot be resumed with `--resume`.
Refuse an `--artifacts` directory that has other files and no `hero-builds.json`. Installation replaced such a directory.
Make a build for every active hero. A hero with fewer than 100 matches at every phase gets a build from the item effects of all heroes, with the `limited` label. Earlier versions skipped the hero and kept its build from the previous patch.
Reject a catalog without builds. A run with zero matches replaced the artifacts with an empty catalog.
Keep the builds when one ability order request fails. The build then has no ability order. The run stops when every request fails.
An active hero is a hero that a player can select. The source capture and the build production use one rule.
`status` reports a managed build with the legacy `v1` marker as stale. `sync` replaced such builds, but `status` ignored them.
The installer and `status` classify the private builds with one scan. A build that the tool cannot parse stays in place in both, with a warning.
The backup manifest no longer records `out_of_scope_sha256`. Nothing read it.
The next local build ID is above the selected build in `LastUsedBuilds`.
Stop a run whose match window has no ranked matches, before the fold split. The fold boundaries are the 60% and 80% quantiles of the match start times, as before, without the unused time-share fallback.
Stop a build when the extracted landmark states lack an evaluation landmark, which a changed `select_landmark_states.sql` would cause.
Send the workspace version in the HTTP `User-Agent` header.
Move the build tag catalog, the tag assignment, and the mechanics text cleanup to `deadlock-guides`. `deadlock-guides` no longer depends on `deadlock-input`.
The Markdown export uses the sentences of the Steam description, with the same phase labels and soul window format in its tables.
Remove unread code: the `observed_players` column, the implementation fingerprint of all sources, the trace reader branches for events that no writer makes, and API options that never changed.
Trim the patch title. The Steam description showed the leading space of the feed title.
Validate the patch identity and the cohort timestamps of a catalog. A patch post needs a title, a date, a source, and a GUID.
Record the fingerprint of the extraction SQL in the run manifest. `--resume` rejects a run that other extraction SQL made.
The run manifest no longer records the production method, the implementation fingerprint, or the extracted minimum badge.

### Fixed

Retry a remote file alone after it stops at the memory limit during the parallel download. One first build of an 18-day patch stopped with `Out of Memory Error` during the download. Other errors still stop the run at once.

### Added

Add the experiments `estimate_enemy_hero_counters` and `compare_variant_contrasts`. `compare_variant_agreement` takes the variant rule as an argument.
Record experiments E38 to E41 in `docs/research-log.md`. Melee items do not win less against Vindicta, Grey Talon, Lash, and Celeste (E38).
Add `--variant-distinct-items` and `--variant-separation` to `build` and `sync`. The defaults are the tested rules.
Use catalog schema 9, which records the selection rules in `rules` when they differ from the defaults. Schema 8 and earlier catalogs remain readable.
Record the build tags and ability orders of a run in `raw/api-inputs.json`, so a resumed run produces the same catalog.
Add `explain_variant_candidates`, which reports the gate that rejects each alternate build candidate.
Record 36 experiments of the build method in `docs/research-log.md`.
Add experiment examples in `crates/deadlock-analysis/examples`, with a placebo test for each test model.
Add the isolated `check_variants` and `check_item_statistics` executables to `scripts/check_repository.sh`.

## [0.2.0] - 2026-11-02

### Changed

Make one build for every active hero.
Estimate the effect of each item with a hierarchical ridge logistic regression at eight landmark times.
Compare owners with players at the same time, net worth, team lead, and rank.
Assemble MAIN CORE in lane, mid-game, and late-game phases from items that players use, tilted toward items with a positive effect.
Order MAIN CORE by the median net worth at purchase.
Show situational TIER 1 to TIER 4 items with a positive effect.
Select the key item by effect and by how much more this hero uses it than other heroes.
Test each build on the latest 20% of matches and show `strong`, `moderate`, or `limited` confidence.
Start each description with the key ability, the key item, and its power spike.
Infer ability focus from supported CORE imbue targets, current item properties, and ability upgrade order.
Use `ability + key item` titles, with the first fully upgraded ability as the fallback when focus evidence is weak.
Keep hero names out of titles.
State the inferred focus and the first fully upgraded ability separately.
Show four lines for each item: the game phase, the win rate, the pick rate, and the soul window.
Give each build category the size that the game command Compact All gives it.
Lower the default minimum rank from `emissary-i` to `ritualist-i`.
Write `hero-builds.json` and one Markdown file per hero. Replace the complete artifact directory on each run.
Include the analysis code in every build. The `analysis` feature no longer exists.
Download only ranked matches in the selected rank range, and read the remote data with 64 threads.
With one week of matches, a build takes about 2 minutes instead of about 11 minutes.
Each analysis run uses 0.9 GiB instead of 4.3 GiB.
Keep a cache of the downloaded rows of each remote file in `offline/cache`.
A run downloads only the remote files that are new since the last run.
A second build on the same day takes about 20 seconds.
Send the ability order requests from four threads during the local analysis.
After a successful build, remove the other analysis runs whose name has the automatic format.
Describe every option in `--help`.
Name the update command when `status` finds stale builds.

### Removed

Remove the admission method with exact core sets, Eclat, Leiden, and pairwise ordering.
It gave builds for only 2 to 8 of 40 heroes in the first days of a patch.
Remove the strategy context, policy, narrative, and evidence artifacts.
Remove the `refresh-evidence`, `quality-report`, `preview`, `install-artifacts`, `export-context`, and `generate-narratives` commands.
Remove rank expansion, subset bundles, and the API response cache.

### Fixed

Read the remote match catalog in the DuckDB 2.0 storage format.
Do not treat hero release posts in the patch feed as patches. They reset the match window to a few hours.
Verify all seven source JSON fingerprints before resuming an extracted run.
Check the current patch and client version in the shared installation function for both `sync` and `install`.
Restore native IMBUE ABILITY selection for MAIN CORE and situational items with sufficient evidence.
Store imbue evidence and inferred ability focus in catalog schema 5. Earlier catalogs require regeneration.
Report the installed cache as current after a partial sync when the synced heroes match.
Require a valid SHA-256 fingerprint before restoring a Steam backup.
Recover interrupted artifact installation under the artifact lock.

### Added

Use `bash scripts/check_repository.sh` for the shared local and CI verification command.
Run isolated executable checks with temporary Steam caches and the existing KV3 reference fixture.
These checks do not certify live builds.

## [0.1.0] - 2026-08-01

### Added

Add `deadlock-build-sync sync` to generate and safely install private Deadlock hero builds, with Linux as the primary platform.
Use analytics for item tiers, ability paths, purchase windows, and duration curves.
Add staged Codex narrative generation with schema and semantic validation.
Reuse compatible artifacts through fingerprints and provide explicit regeneration controls.
Add Steam account discovery, backups, atomic cache replacement, and restoration.
Add local linting, type checking, tests, packaging checks, and GitHub Actions CI.

[Unreleased]: https://github.com/sxndmxn/deadlock-build-sync/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/sxndmxn/deadlock-build-sync/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/sxndmxn/deadlock-build-sync/releases/tag/v0.1.0
