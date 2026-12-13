# Architecture

Deadlock Build Sync produces ranked-match builds for all active heroes. It installs managed builds in Steam after validation and backup. [VISION.md](../VISION.md) states the product goal. [Build method](build-method.md) defines the analysis and build rules.

## Crate dependencies

The arrow points from a caller to its dependency. Cargo manifests define the edges. Arch-lint checks imports against the rules in [AGENTS.md](../AGENTS.md).

```mermaid
graph TD
  CLI[deadlock-build-sync] --> Analysis[deadlock-analysis]
  CLI --> Steam[deadlock-steam]
  CLI --> Input[deadlock-input]
  CLI --> Guides[deadlock-guides]
  CLI --> Data[deadlock-data]
  Analysis --> Input
  Analysis --> Guides
  Analysis --> Data
  Steam --> Guides
  Steam --> Data
  Input --> Data
  Guides --> Data
```

## Module responsibilities

| Crate | Modules | Responsibility and entry points |
| --- | --- | --- |
| CLI | `main`, `cli`, `cli_arguments`, `cli_commands`, `cli_paths`, `cli_output` | Parse options, resolve paths, dispatch commands, and report exit status. |
| CLI | `build_workflow`, `artifact_transaction`, `freshness` | Generate catalogs, export artifacts, request installs, and compare installed builds. |
| Data | `artifact`, `json`, `error`, `execution_trace`, `trace_summary` | Resolve home and state paths, validate JSON, and write files atomically. Own errors, trace records, and trace summaries. |
| Data | `rank`, `patch`, `statistics`, `time` | Define shared rank ranges, patch identity, observation counts, and time conversion. |
| Input | `api`, `api_options`, `api_session`, `api_analytics`, `api_assets`, `api_patch`, `api_sources`, `http_client` | Collect JSON through the synchronous API, validate responses, and handle transport retries. |
| Analysis | `refresh`, `refresh_configuration`, `run_manifest`, `sources`, `api_inputs` | Freeze the patch, assets, cohort, and production API inputs. Open or resume a protected run. |
| Analysis | `extraction`, `database`, `sql_resources`, `run_inputs` | Copy match data from DuckLake, maintain the remote-file cache, and read typed local analysis inputs. |
| Analysis | `item_effects`, `ridge_logistic`, `item_imbues`, `item_statistics` | Estimate effects, select supported imbue targets, and count item purchases and wins. |
| Analysis | `hero_build_production`, `hero_assembly`, `build_assembly`, `build_variants`, `counter_items`, `build_evaluation`, `landmarks` | Produce and evaluate core, situational, counter, and additional build choices. |
| Analysis | `run_study`, `experiments` | Prepare default model inputs for production and research. Compare models and build choices in experiments. |
| Guides | `hero_build`, `ability_focus`, `ability_order`, `build_tags`, `build_tag_catalog` | Own the catalog contract and select the build's ability focus, ability order, and tags. |
| Guides | `build_title`, `build_text`, `build_markdown`, `hero_presentation`, `presentation`, `mechanics_text` | Format validated evidence for Markdown and Steam. Define the panel layout and managed trailer. |
| Steam | `cache_discovery`, `cache_location`, `steam_identity`, `process_check` | Resolve the local Steam account and files. Check that Deadlock has stopped before a write. |
| Steam | `cache_read`, `cache_scan`, `cache_request`, `cache_plan`, `cache_status`, `build_metadata` | Read cache sections, classify managed builds, plan changes, and compare expected content with the cache. |
| Steam | `cache_transaction`, `cache_backup`, `cache_restore`, `cache_files` | Lock, validate, back up, install, and recover the cache. |
| Steam | `binary_reader`, `kv3_read`, `kv3_header`, `kv3_streams`, `kv3_decode`, `kv3_legacy`, `kv3_compression`, `kv3_value`, `kv3_encode` | Read and write Steam key-value binary formats. |
| Steam | `protobuf_encode`, `protobuf_fields`, `protobuf_schema` | Serialize Steam build messages and read the fields needed to identify installed builds. |

Catalog validation uses the shared ability order rule. Asset selection and presentation use the catalog. The architecture check rejects dependencies from the catalog to those callers.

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
| Match cache | DuckDB extraction writes and reads `offline/cache/remote-players-<hash>.duckdb`. | The key includes cohort filters and cache SQL. Each file record includes the deletion metadata digest. The snapshot history must confirm that the rows remain valid. An exclusive lock protects the shared cache during extraction and cleanup. |
| Generated artifacts | CLI stages and replaces the artifact directory. Guides validate and serialize `hero-builds.json`. Install and status read it. | The catalog records the schema and method. Install and status derive the snapshot identity from the catalog. The journal records both catalog digests. The installer verifies the selected catalog under the publication lock and holds it through the cache write. |
| Steam cache | Steam and the guarded cache transaction write `cached_hero_builds.kv3`. Install and status read it. | Keep local build IDs, favorites, saved selections, unrelated builds, supported binary versions, and managed markers compatible. Exchange the validated files atomically. Compare the displaced file with the backup. Retain it separately for writes through an open file descriptor. |
| Steam backups | Steam transaction code writes `backups/<account-id>/<timestamp>/`. Restore reads the manifest and cached bytes. | The manifest records the account, path, replacement state, and hashes. Restore requires a complete backup and a matching identity. The backup may include Steam Cloud metadata. |
| Trace | Data records and reads `traces/<session>/trace.jsonl`. CLI requests a summary. | The trace writer maintains an active marker and a size limit. Cleanup considers completed traces. |

## Tools and enforcement

The workspace uses synchronous Rust and DuckDB SQL. Clap defines CLI inputs. Serde handles JSON contracts. Prost defines Steam messages. The existing native codecs handle Steam cache data.

The shared gate runs rustfmt, Clippy, Arch-lint, SQLFluff, Rust documentation, Cargo tests, builds, and cargo-deny. CI runs the same gate with release archive verification. Cargo enforces an acyclic crate graph. [Contributor instructions](../CONTRIBUTING.md) list the commands.

Integration tests use public crate interfaces and reference fixtures. A Cargo test checks Rust source for asynchronous code. Keep held-out research comparisons separate from tests of serialization, recovery, and data preservation. [Architecture progress](architecture-progress.md) records the known gaps and their verification.
