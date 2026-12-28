# Architecture

Deadlock Build Sync produces ranked-match builds for all active heroes. It installs managed builds in Steam after validation and backup. [VISION.md](../VISION.md) states the product goal. [Build method](build-method.md) defines the analysis and build rules.

## Package dependencies

The arrow points from a caller to its dependency. The `package.blood` manifests define the edges and the capabilities. The compiler rejects other references. [AGENTS.md](../AGENTS.md) states the ownership rules.

```mermaid
graph TD
  CLI[deadlock.cli] --> Analysis[deadlock.analysis]
  CLI --> Steam[deadlock.steam]
  CLI --> Input[deadlock.input]
  CLI --> Guides[deadlock.guides]
  CLI --> Data[deadlock.data]
  CLI --> Curl[deadlock.curl]
  Research[deadlock.research] --> Analysis
  Curl --> Input
  Analysis --> DuckDB[deadlock.duckdb]
  Analysis --> Input
  Analysis --> Guides
  Analysis --> Data
  Steam --> Guides
  Steam --> Data
  Input --> Data
  Guides --> Data
  Checks[deadlock.checks] --> Data
```

## Module responsibilities

| Package | Modules | Responsibility and entry points |
| --- | --- | --- |
| CLI | `main`, `arguments`, `commands`, `paths` | Parse options, resolve paths, dispatch commands, and report exit status. |
| CLI | `build_workflow`, `artifact_transaction`, `freshness` | Generate catalogs, export artifacts, request installs, and compare installed builds. |
| Data | `artifact`, `json`, `text`, `error`, `execution_trace`, `trace_summary` | Resolve home and state paths, validate JSON, and write files atomically. Own errors, trace records, and trace summaries. |
| Data | `rank`, `patch`, `statistics`, `time`, `source_time` | Define shared rank ranges, patch identity, observation counts, and time conversion. |
| Input | `api`, `api_options`, `api_session`, `api_analytics`, `api_assets`, `api_patch`, `api_sources`, `http_client`, `http_transport`, `uri` | Collect JSON through the synchronous API, validate responses, and handle transport retries. Define the transport service. |
| Curl | `transport` | Send one HTTPS request through libcurl with time and size limits. |
| Analysis | `refresh`, `run_configuration`, `run_manifest`, `sources`, `catalog_assets`, `ability_inputs` | Freeze the patch, assets, cohort, and production API inputs. Open or resume a protected run. |
| Analysis | `extraction`, `database`, `sql_resources`, `run_inputs`, `progression` | Copy match data from the remote Vortex files, maintain the remote-file cache, and read typed local analysis inputs. |
| Analysis | `item_effects`, `inventory_effects`, `ridge_logistic`, `item_imbues`, `item_statistics` | Estimate effects, select supported imbue targets, and count item purchases and wins. |
| Analysis | `hero_build_production`, `hero_build_assembly`, `hero_assembly`, `build_assembly`, `purchase_order`, `build_variants`, `community_builds`, `counter_items`, `build_evaluation`, `landmarks`, `landmark_states` | Produce and evaluate core, situational, counter, and additional build choices. |
| Analysis | `run_study` | Prepare default model inputs for production and research. |
| Research | `main` and one module for each experiment group | Compare models and build choices on extracted runs. |
| DuckDB | `native`, `session`, `cell` | Own the DuckDB C interface, bound parameters, and result rows. |
| Guides | `hero_build`, `hero_build_json`, `hero_build_validation`, `ability_focus`, `ability_order`, `build_tags`, `build_tag_catalog` | Own the catalog contract and select the build's ability focus, ability order, and tags. |
| Guides | `build_title`, `build_text`, `build_markdown`, `hero_presentation`, `presentation`, `mechanics_text`, `html_entities` | Format validated evidence for Markdown and Steam. Define the panel layout and managed trailer. |
| Steam | `cache_discovery`, `cache_location`, `steam_identity`, `process_check` | Resolve the local Steam account and files. Check that Deadlock has stopped before a write. |
| Steam | `cache_read`, `cache_scan`, `cache_request`, `cache_plan`, `cache_status`, `build_metadata` | Read cache sections, classify managed builds, plan changes, and compare expected content with the cache. |
| Steam | `cache_transaction`, `cache_backup`, `cache_restore`, `cache_files` | Lock, validate, back up, install, and recover the cache. |
| Steam | `binary_reader`, `kv3_read`, `kv3_header`, `kv3_streams`, `kv3_decode`, `kv3_legacy`, `kv3_compression`, `kv3_value`, `kv3_encode` | Read and write Steam key-value binary formats. |
| Checks | `main`, `repository`, `guards`, `code_rules`, `source_text`, `golden_paths`, `vision`, `sql_resources`, `duckdb_build`, `release_package`, `commands` | Check the repository rules, build the pinned DuckDB, write the SQL resources, and make the release archive. |
| Steam | `protobuf_encode`, `protobuf_decode`, `protobuf_fields`, `protobuf_schema` | Serialize Steam build messages and read the fields needed to identify installed builds. |

Catalog validation uses the shared ability order rule. Asset selection and presentation use the catalog.

## Command flows

| Command | Flow |
| --- | --- |
| `build` | Validate the output directory. Freeze or resume an analysis run. Produce a validated catalog. Stage and replace the artifact directory. |
| `sync` | Check the game process and resolve the Steam account. Run the build workflow. Prepare and install a managed cache update. |
| `install` | Read the catalog and verify the patch and client version. Compare managed identities. Validate, back up, and replace the cache. |
| `status` | Read the artifact and current patch. Compare the expected and installed builds. Report current, unavailable, malformed, missing, or stale stages. |
| `restore` | Check the game process and lock the cache. Validate the selected backup. Back up the current cache if it exists. Restore the selected file. |
| `trace-summary` | Read the JSON Lines trace. Summarize timed command and operation records. |

## State ownership

The state root uses `XDG_STATE_HOME` or the home directory. CLI options select explicit artifact, account, and cache paths. Steam account selection uses local files. API reads use public endpoints and require no account credential.

| Store | Writers and readers | Contract and recovery |
| --- | --- | --- |
| Analysis run | Refresh writes `offline/results/<run-id>/manifest.json` and the database. Production and research read the run. | The run lock protects reuse and cleanup. The manifest records the schema, cohort, extracted counts, source hashes, and extraction SQL hash. Resume requires version 3 and verifies the database and all recorded input digests. |
| Run inputs | Analysis writes five source JSON files, the build inputs, and the development ability orders. Extraction and production consume them. | Source contents have individual fingerprints. The API input file preserves ability queries and build tags for replay. The record distinguishes failures from successful empty responses. Only an incomplete run can retry failures. |
| Match cache | DuckDB extraction writes and reads `offline/cache/remote-players-<hash>.duckdb`. | The key includes cohort filters and cache SQL. Each file record has a digest of the size, row count, and build time in the manifest. A changed digest removes the rows of the file. An exclusive lock protects the shared cache during extraction and cleanup. |
| Generated artifacts | CLI stages and replaces the artifact directory. Guides validate and serialize `hero-builds.json`. Install and status read it. | The catalog records the schema and method. Install and status derive the snapshot identity from the catalog. The journal records both catalog digests. The installer verifies the selected catalog under the publication lock and holds it through the cache write. |
| Steam cache | Steam and the guarded cache transaction write `cached_hero_builds.kv3`. Install and status read it. | Keep local build IDs, favorites, saved selections, unrelated builds, supported binary versions, and managed markers compatible. Exchange the validated files atomically. Compare the displaced file with the backup. Retain it separately for writes through an open file descriptor. |
| Steam backups | Steam transaction code writes `backups/<account-id>/<timestamp>/`. Restore reads the manifest and cached bytes. | The manifest records the account, path, replacement state, and hashes. Restore requires a complete backup and a matching identity. The backup may include Steam Cloud metadata. |
| Trace | Data records and reads `traces/<session>/trace.jsonl`. CLI requests a summary. | The trace writer maintains an active marker and a size limit. Cleanup considers completed traces. |

## Tools and enforcement

The workspace uses Blood and DuckDB SQL. The CLI, JSON, KV3, and protobuf code has no external package. DuckDB is a static library that `deadlock.checks` builds from a pinned source archive. HTTPS requests use the libcurl system library and its certificate store. `packages/analysis/sql` holds the SQL files. `blood run deadlock.checks.main -- sql-resources` writes them into `sql_resources.blood`.

The shared gate runs the Blood checker, linter, and tests, SQLFluff, and the build. CI runs the same gate with release archive verification. [Contributor instructions](../CONTRIBUTING.md) list the commands.

Tests use reference fixtures and temporary files. Keep held-out research comparisons separate from tests of serialization, recovery, and data preservation. [Architecture progress](architecture-progress.md) records the known gaps and their verification.
