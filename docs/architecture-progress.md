# Architecture progress

The refactoring baseline is `857b277`. Work takes place on `refactor/architecture-governance` in a separate worktree. The original checkout retains the owner's uncommitted changes.

[Architecture](architecture.md) describes the ownership and contracts. [Decision log](decision-log.md) records implementation decisions.

## Verification baseline

1. `bash scripts/check_vision.sh` passed.
2. `bash scripts/check_repository.sh` failed only at cargo-deny. Formatting, complexity, Clippy, architecture, SQL, documentation, builds, executable fixtures, and CLI help passed.
3. Cargo-deny passed its dependency ban, license, and source checks. Its advisory check failed on the unmaintained status of `chrono`. DuckDB and Arrow also depend on `chrono`. [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html)

4. The offline Nov 27 replay passed. It produced 85 builds for 42 heroes, 42 Markdown files, and the Steam presentation.

## Task pool

| Task | Evidence | Status |
| --- | --- | --- |
| Define landmark policy once | The assembly and evaluation constants overlap. The landmark query listed all snapshot times again. | Complete |
| Share model preparation | Production separately created the default development and all-match fits available in `RunStudy`. | Complete |
| Consolidate presentation ownership | The CLI formatted Markdown through guide functions that no other crate needs. | Complete |
| Remove guide dependency cycles | Catalog validation depended on ability selection and Steam presentation. Both depended on the catalog. | Complete |
| Move source requests to input | Analysis constructed API paths and client-version queries for source capture. | Complete |
| Centralize recorded source names | Capture and production repeated snapshot file names. Refresh and production also repeated the patch read. | Complete |
| Compare persisted JSON readers | Four typed file readers share bounded JSON loading. The original checkout has a typed reader and two migrated callers. | Pending integration of existing edits |
| Link executable checks to production | Three analysis checks and two CLI safety checks compiled production modules through `#[path]`. | Complete |
| Define tool versions once | The gate, CI installation, and contributor instructions repeated versions. | Complete |
| Check configuration, traces, errors, and permissions | The CLI and data crate repeated path and trace rules. Request failures remain owned by their transport. | Complete |
| Review cache, storage, and research exceptions | The existing decision log identifies compatibility and experiment-specific behavior. | Reviewed |
| Resolve the dependency advisory | The baseline check rejects `chrono`. A replacement must account for the DuckDB and Arrow dependency chain. | Pending dependency decision |

## Completed batches

### Record architecture and baseline

The architecture map records the existing boundaries and storage contracts. Independent review confirmed the crate graph and safety ownership. The review corrected the wording for catalog identity, freshness, and the dependency gate.

Commit subject is `docs: record architecture and baseline verification`.

### Define landmark policy once

The landmark module owns all eight snapshot times and each subset. Production and research use the same query with a bound list. Independent review verified the time order, integer type, and caller migration.

The gate reached the existing cargo-deny advisory. The Nov 27 replay produced byte-identical catalog, Markdown, and Steam presentation files.

Commit subject is `refactor(analysis): define landmark policy once`.

### Share default model preparation

Production uses the same development and all-match fits as research. It closes DuckDB before fitting. Independent review verified fold membership, state order, and the scope of temporary allocations.

The gate reached the existing cargo-deny advisory. The Nov 27 replay reproduced the catalog, Markdown, and Steam presentation. The development fit now uses the same progress message in both workflows.

Commit subject is `refactor(analysis): share default model preparation`.

### Consolidate build presentation

Guides now own the pure Markdown renderer as well as Steam presentation. The CLI calls the renderer and owns the directory transaction. The move removes the low-level formatting exports. Independent review confirmed the renderer body and verified that variant title checks use rendered output.

The gate reached the existing cargo-deny advisory. The Nov 27 catalog, Markdown, and Steam presentation matched the baseline byte for byte.

Commit subject is `refactor(guides): own Markdown build presentation`.

### Move source requests to input

Input owns the six requests and their shared endpoint names. Analysis still owns selection, file names, hashes, and the captured manifest. A loopback fixture checks the order, query parameters, selected asset version, and response contents. Independent review confirmed request and snapshot compatibility.

The gate reached the existing cargo-deny advisory. The Nov 27 replay matched the baseline catalog, Markdown, and Steam presentation.

Commit subject is `refactor(input): own source capture requests`.

### Link executable checks to production

Five checks now use linked production code or a fixed wire reference. The analysis checks use the optional `reference-checks` feature. Default CLI builds exclude it.

The artifact fixture verifies recovery, lock refusal, and rejection before extraction through the CLI. It uses a temporary state directory. Independent review decoded the wire reference and confirmed the three expected imbue fields.

Arch-lint rejected the old source inclusions with the new rule. The migrated tree passed Arch-lint. The gate passed the executable checks with tracing enabled in the parent environment. Cargo-deny reported the baseline advisory.

Commit subject is `test: link executable checks to production code`.

### Define verification-tool versions once

The shared gate installs the pinned tools when requested. CI and contributor instructions use the same command. The Rust pin comes from `rust-toolchain.toml`. Local utility versions keep the earlier presence checks.

Independent review verified both modes. A mock Cargo command received the six expected locked installs. Shell syntax and the executable checks passed. Cargo-deny reported the baseline advisory.

Commit subject is `build: share verification tool configuration`.

### Remove guide dependency cycles

Catalog validation owns the build path and focus support rules. Ability order owns the first complete upgrade. Presentation owns panel names. These moves removed the catalog dependencies on its callers.

Independent review confirmed the dependency direction and rule semantics. The import check rejected the previous dependencies, relative imports, and a crate-root re-export. The syntax check rejected asynchronous blocks and await expressions in reference sources. It accepted an inert macro token.

The gate reached the existing cargo-deny advisory. The Nov 27 replay matched the baseline catalog, Markdown, and Steam presentation.

Commit subject is `refactor(guides): remove catalog dependency cycles`.

### Consolidate paths and trace contracts

Data owns home validation, the state directory name, and the trace reader and writer. Independent review confirmed the original trace fields, size limits, and path behavior.

Both trace summary modes and three path error cases matched the baseline. New traces retained the expected event order. The offline build replay matched all recorded outputs. The gate reached the existing cargo-deny advisory.

Commit subject is `refactor(data): own state paths and trace formats`.

### Centralize the recorded source contract

The snapshot module owns the file names and the patch reader. Capture, verification, extraction, and production use these definitions. Independent review confirmed the file order, patch cutoff, and dependency direction.

The gate reached the existing cargo-deny advisory. The Nov 27 replay matched the baseline.

Commit subject is `refactor(analysis): share recorded source file names`.

## Audit disposition

| Area | Disposition |
| --- | --- |
| Player presentation | Guides own the Steam and Markdown renderers. Their text uses build evidence. The Steam layout remains a game contract. |
| Build rules | Analysis owns model preparation, landmark policy, and selection. Guides own catalog identity and validation. |
| API and errors | Input owns HTTP requests and rate control. DuckDB retry rules cover remote reads and memory failures. Each retry has its own failure condition. |
| State and persistence | Analysis owns run and cache state. CLI owns artifact directory replacement. Steam owns guarded cache writes and backups. |
| Configuration and diagnostics | Shared paths and trace rules have one owner. CLI options select paths, rank bounds, and trace mode. |
| Permissions and account selection | The CLI selects the local account. Steam checks the game process and destination identity. Cache replacement preserves file permissions. |
| Compatibility | Catalog schemas 5 through 9, the legacy managed marker, and legacy KV3 layouts have existing readers. Keep these readers for existing artifacts and caches. |
| Research and verification | Experiments keep their documented model settings. Executable checks link production code. The local and CI gate use one tool configuration. |
| Dependencies | Cargo's crate graph and the direct module import scan found no cycles after the guide fix. Arch-lint enforces the catalog dependency direction. |

## Pending decisions

1. Resolve the `chrono` advisory when the DuckDB and Arrow dependency chain permits it. Keep the current advisory rule.
2. Integrate the original checkout's typed JSON reader before migrating recorded API inputs and backup manifests. Preserve size limits, compatibility, and error context.
3. Keep the documented single-build cache behavior until the owner selects concurrent cohort support. That change affects cache lifetime and cleanup.
4. Keep restore selection, backup retention, and Steam Cloud metadata behavior until the owner selects new recovery rules.
5. Keep the recorded patch classification and research definitions. Changes need source evidence or a research decision.

## Record for each batch

Record the affected contract and callers, selected option, deleted code, review result, exact checks, and commit subject. Group changes that solve one ownership problem.
