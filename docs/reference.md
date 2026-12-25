# Command reference

## Commands

| Command | Purpose |
| --- | --- |
| `sync` | Make builds for all heroes and install them with a cache backup |
| `build` | Make builds for all heroes without Steam |
| `install` | Install the builds in the artifact directory |
| `status` | Show whether the builds match the current patch and whether Steam has them |
| `restore` | Restore the last verified installation backup. Save the current cache if it exists. See [Steam cache backup and recovery](steam-cache.md) |
| `trace-summary` | Show a trace summary |

Use `COMMAND --help` for options.

The CLI finds Steam caches in native, legacy, Flatpak, and Snap locations.
Use `--account-id` or `--cache-path` to select a cache.

## Check installation status

`status` gives exit code 0 when the builds match the current patch and client version and Steam has them.
Exit code 2 means that a new sync is necessary. Exit code 1 means that an input is malformed or unavailable.
It ignores build titles and Steam identity timestamps.

`sync` and `install` compare the builds with the current patch and client version from the API before installation.
The installation stops if these identities are different or the check is not possible.

## Options

| Option | Default | Scope |
| --- | --- | --- |
| `--min-rank` | `ritualist-i` | Lowest average match rank |
| `--max-rank` | `eternus-v` | Highest average match rank |
| `--since` | Current patch | First match start time (ISO 8601, UTC) |
| `--as-of` | Now | Last match end time (ISO 8601, UTC) |
| `--extraction-memory-mb` | 12000 | Database memory limit in decimal MB |
| `--extraction-threads` | 8 | Database threads. The match download uses at least 64 |
| `--run-id` | Current time | Name of the analysis run |
| `--resume` | Off | Reuse the extracted matches of `--run-id` |
| `--variant-distinct-items` | 1 | Expensive CORE items that an additional build and each installed build must each have without the other |
| `--variant-separation` | 0.3 | Smallest cost share of the different expensive items between an additional build and each installed build |

The two variant options control how different an additional build must be. Smaller values accept more similar additional builds.
`hero-builds.json` records the values in `rules`. The defaults are the tested rules. See [Build method](build-method.md#additional-builds).

## Run records

DuckDB downloads ICU, Vortex, and HTTPFS extensions if they are missing.
Run manifest version 3 records the API origin, cohort, method, rules, snapshot, counts, and extraction SQL digest.
The CLI checks the database digest and the fingerprints of all five source JSON files.
For an older or unverifiable run, omit `--resume` and use a new run ID.
You can still read valid older catalogs.
Missing files, changed contents, and incomplete or malformed fingerprints stop the run.
JSON spacing and object key order do not affect these fingerprints.
The first build of a run records the build tags and ability orders from the API in `raw/api-inputs.json`.
The build records ability orders for the development period separately in `raw/development-ability-inputs.json`.
The manifest records the request time limits and a SHA-256 digest for each API input file.
An incomplete run retries failed requests with its original settings. A successful empty response remains valid.
If some requests fail, the CLI reports the affected heroes separately for main, variant and development orders.
Start a new run to request missing orders after completion.
A complete run uses only the recorded inputs for analysis.

## Checks before installation

Installation checks the current patch, heroes, ability orders, imbues and shop items.
It checks cumulative CORE costs against the purchase targets and credits each consumed component once.
The installer checks the selected catalog again after the API requests. It holds the artifact lock until the Steam write finishes.

## Network limits

Use HTTPS for external API requests. The CLI permits HTTP only for explicit loopback addresses.
The client rejects redirects and limits both encoded and decoded bodies to 512 MiB each.
Source requests have a total limit of 600 seconds. Other API requests have a limit of 180 seconds.
Each limit includes all attempts and delays.

## Files

The default artifact directory is `$XDG_STATE_HOME/deadlock-build-sync/artifacts`.
If `XDG_STATE_HOME` is not set, the CLI uses `~/.local/state/deadlock-build-sync/artifacts`.
The directory contains `hero-builds.json` and one Markdown file per hero in `builds/`.
Each Markdown file includes every catalog build for that hero.
The catalog and installer support distinct variants for the same hero.
The analysis selects a main build and up to two additional builds with distinct item combinations and sufficient match support.
It evaluates each build separately. Similar candidates do not create additional entries.
Additional builds are play style options. Held-out tests found a win signal for them beyond the main build.
Each additional build is tested against the main build, and a build that tests worse is removed.
Each new run replaces the complete directory.
The CLI records each generated path and its digest in `artifact-sha256.json`.
It also checks the generated Markdown against the catalog.
For older directories without a manifest, the CLI must reproduce the guides from a valid catalog.
Unexpected entries, symbolic links, and edited guides stop replacement.
If recovery cannot verify the published catalog, the CLI preserves both artifact sets and the transaction journal.
The error lists the affected paths. Keep these files intact.
Use a separate empty directory with `--artifacts` to retain the previous files.

### Match cache

The CLI keeps the downloaded match rows in `$XDG_STATE_HOME/deadlock-build-sync/offline/cache`, with one entry for each remote file.
The provider lists the current files in `https://data.deadlock-api.com/v2/manifest.json`.
The CLI reuses a file only when its size, row count, and build time in the manifest are unchanged.
It removes the rows of each file that left the manifest or changed.
The run stops if the manifest is not ready, has a new format, or lacks a field of a file.
It also stops if a file has another row count than the manifest.
This change to the extraction SQL requires a new run and a new cache on the first build after the update.
A new patch or other rank options start a new cache and remove the old one.
You can remove the directory at any time. The next run then downloads all files again.
Concurrent runs wait for the shared cache lock during extraction.

### Analysis runs

The CLI keeps analysis runs in `$XDG_STATE_HOME/deadlock-build-sync/offline/results`.
After a successful build, it removes the other runs whose name has the automatic format, such as `20261028T031941Z`.
Named runs stay. Cleanup skips active runs and runs that changed in the last hour.
Research holds a shared lock until the experiment ends.
A failed removal prints a warning and does not stop the command.

## Traces

Use `--trace stages` for workflow events or `--trace calls` for instrumented calls.
`DEADLOCK_BUILD_SYNC_TRACE` accepts the same values. The CLI does not make traces by default.
Worker threads request ability orders. The main thread trace excludes those requests.

```bash
deadlock-build-sync build --trace stages
deadlock-build-sync trace-summary ~/.local/state/deadlock-build-sync/traces/RUN_ID
```
