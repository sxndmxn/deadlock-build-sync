# deadlock-build-sync

[![CI](https://github.com/sxndmxn/deadlock-build-sync/actions/workflows/ci.yml/badge.svg)](https://github.com/sxndmxn/deadlock-build-sync/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

`deadlock-build-sync` makes private Deadlock builds for every hero from public match data.
The CLI installs the builds in Steam's **My Builds** on Linux.

## Install

The command is written in [Blood](https://github.com/anomalyco/blood). `workspace.blood` pins the compiler version.
Install Blood, Clang 16 or later, a C++ compiler, and the libcurl development files.
The first command after the checkout downloads the pinned DuckDB source and compiles it. This step takes about 3 minutes on 10 processor cores.

```bash
git clone https://github.com/sxndmxn/deadlock-build-sync.git
cd deadlock-build-sync
blood run deadlock.checks.main -- build-duckdb
mkdir -p ~/.local/bin
blood build deadlock.cli.main -o ~/.local/bin/deadlock-build-sync
```

The Linux AMD64 release contains the same executable. It needs an x86-64-v3 processor and the `libcurl.so.4` system library.
Install the extracted executable:

```bash
mkdir -p ~/.local/bin
install -m 755 deadlock-build-sync ~/.local/bin/deadlock-build-sync
```

## Use

Stop Deadlock.
Make and install a build for every hero:

```bash
deadlock-build-sync sync
```

`sync` downloads the ranked matches of the current patch, makes the builds, and writes them to the artifact directory.
The current patch is the latest game update in the patch feed. A hero release post does not start a new patch.
Builds improve with more matches. Sync again a few days after a patch, and again later in the patch.
Then it makes a Steam cache backup and installs the builds atomically.
It keeps favorites, selected builds, saved builds, and unrelated private builds.
It replaces only builds with the managed marker.
It prevents writes if Deadlock is in operation or process inspection is not possible.
With one week of matches, the first sync after a patch takes about 2.5 minutes.
Later syncs download only the remote files that changed. A second sync on the same day takes about 20 seconds.

The CLI finds Steam caches in native, legacy, Flatpak, and Snap locations.
Use `--account-id` or `--cache-path` to select a cache.

| Command | Purpose |
| --- | --- |
| `sync` | Make builds for all heroes and install them with a cache backup |
| `build` | Make builds for all heroes without Steam |
| `install` | Install the builds in the artifact directory |
| `status` | Show whether the builds match the current patch and whether Steam has them |
| `restore` | Restore the last verified installation backup. Save the current cache if it exists. |
| `trace-summary` | Show a trace summary |

Use `COMMAND --help` for options.

### Restore a Steam cache

Close Deadlock before you restore a backup.
Use `deadlock-build-sync restore` for the latest successful installation.
Use `deadlock-build-sync restore --backup-id DIRECTORY_NAME` for an older backup.

Find the directory name under `$XDG_STATE_HOME/deadlock-build-sync/backups/ACCOUNT_ID/`.
The default state directory is `~/.local/state`.
Specify only the directory name.
The CLI checks the account, cache path, timestamp, file format, and SHA-256 digest.
Use the explicit option for a backup that predates installation status records.

Each backup starts in the `prepared` state. It becomes `pending` when the CLI records the exchange file.
The CLI uses an atomic file exchange for an existing cache. The filesystem must support this operation.
The CLI checks the displaced file against the backup.
It retains that file separately because another process can still write through an open file descriptor.
The manifest records its location in `displaced_path`. The usual name is `displaced-cache.kv3`.
If a hard link is unavailable, keep the exchange file at the reported path.
Restore always uses the verified copy of `cached_hero_builds.kv3`.
If another writer changed the cache, the CLI keeps the displaced data and reports the affected paths.
If an installation fails after the exchange, the CLI puts the original cache back.
It first makes a backup of the replaced cache with the operation `automatic_recovery`.
If this recovery also fails, the CLI keeps the backups and names the files to check.
The recovery does not change a cache that another program wrote, and it does not write while Deadlock runs.
A cancellation before exchange leaves an aborted backup. The CLI never overwrites an existing file when restoring a missing cache.
New backup directories use mode `0700`. New backup files use mode `0600`.

#### Recover an interrupted exchange

1. Close Deadlock and Steam.
2. Copy the live cache, the entire backup directory and the reported exchange file to separate storage.
3. Verify the Steam account and destination path against `manifest.json`.
4. Compare the SHA-256 digests with `cache_sha256` and `replacement_sha256`.

The CLI reconciles an exact pair automatically on the next install or restore.
If the files contain a third version, keep all copies.
Identify the intended version before you continue.
Move the unresolved backup directory outside the account backup directory with its manifest intact.
Keep the exchange file until you verify the recovered cache.
Never mark an uncertain replacement as committed.

Use UTF-8 paths for the cache, state and artifacts.
An older manifest with the replacement character `U+FFFD` can refer to more than one path.
Verify the original account and path from independent records.
Verify the saved cache digest before manual recovery.
Keep the original backup intact. Do not use a guessed path.

### Check installation status

`status` gives exit code 0 when the builds match the current patch and client version and Steam has them.
Exit code 2 means that a new sync is necessary. Exit code 1 means that an input is malformed or unavailable.
It ignores build titles and Steam identity timestamps.

`sync` and `install` compare the builds with the current patch and client version from the API before installation.
The installation stops if these identities are different or the check is not possible.

## The builds

Each build has these parts:

1. **MAIN CORE**: the items to buy from left to right.
2. **VS WEAPON, VS SPIRIT, and VS SUSTAIN**: counter items from the mid game, for the main damage type of the enemy team and for enemy healing. Each run repeats the counter test and removes a panel when the run contradicts it.
3. **TIER 1 to TIER 4**: situational items for the matching shop tier. Buy one instead of a CORE item when the match makes it a better choice.
4. **Ability order**: the most common complete ability order at this rank.
5. **Description** gives a short purchase plan, the key ability, and the key item. It gives the power spike, measured win rate differences, confidence, and match data.

A hero can have a main build and up to two additional builds. Each additional build is tested against the main build on held-out matches.
A build that tests worse than the main build is removed. A star marks the recommended build. For a hero with one build, it is that build.
For a hero with several builds, the recommended build is the additional build that tests best and clearly better than the main build. Without such a build, it is the main build.

The analysis also checks [community builds](https://deadlock-api.com/analytics/builds) for each hero.
It uses the purchases of the players who started with the public build, in the same ranked matches.
A candidate must beat the main build on held-out matches. It must also beat a generated alternative that already leads.
The generated builds stay when the evidence is weak or the public index is unavailable.
Open `raw/community-comparison.json` in the analysis directory to see each decision.
See [Community builds](docs/build-method.md#community-builds).

Each title shows the observed win rate of similar CORE purchases, for example `★ 55.2% WR Flog + Sharpshooter`.
The star `★` marks the recommended build of each hero.
A test match counts when the player owns at least 50% of the planned CORE by cost at 20 minutes.
The description gives the wins and the matches. A build without such a match shows `WR N/A`.
The rate shows how those matches ended. It does not show that the build causes wins.

Build titles use `Steam name | ability + key item` when CORE items support a clear ability focus.
Otherwise, titles name the first fully upgraded ability from the selected ability order.
Titles use only the key item when no supported ability name is available.
A title that is too long with the win rate uses only the key item.
Titles omit hero names and stay within 50 characters.
The title states the inferred focus, and the ability panel states the upgrade order.

This historical Seven example used the earlier conversion from log odds. The sample contained 1,500 matches.

```text
Play around Power Surge with Toxic Bullets at about 19k net worth.
Ability order: max Power Surge first.
WIN RATE VS NO CORE: -5.2 pts at equal net worth
WIN RATE VS MAIN BUILD: -20.6 pts, z=-1.6
POWER SPIKE: Toxic Bullets at 19k
CONFIDENCE: limited, n=301
DATA: Ritualist I–Eternus V, 2026-11-05 to 2026-11-08
```

A main build has no `VS MAIN BUILD` line. Four lines after the stat lines identify the build to the installer.
`VS NO CORE` compares players who own all CORE items of the phase with players who own none, at equal net worth, in percentage points.
`VS MAIN BUILD` is the contrast with the main build. A z of 2 or more tests better, and a z of −2 or less removes the build.
Both values use a 50% baseline and the fitted log odds from the held-out test.
They estimate an association. They cannot establish causation or predict the actual win rate of players who follow the build.
The comparison requires 200 states, 20 distinct matches on each side, and independent variation after adjustment.
The CLI keeps variants with insufficient evidence and shows `Comparison unavailable`.
Catalogs before schema 13 lack these counts. Their comparisons cannot select the recommended build.
The Markdown file explains each number in full sentences.
On a short run, almost every star marks the default main build, because the test finds few clear differences.

Each item shows four lines:

```text
TARGET NET WORTH: 12000
ITEM WIN RATE: 52.3% (523/1000)
PICK RATE: 50.0% (1000/2000)
SOUL WINDOW: 8k-16k
```

Buy MAIN CORE items from left to right at their target net worth.
The target includes earlier CORE purchases and credits any owned upgrade components.
Optional items show the phase when the analysis selected them.
The item win rate is wins divided by buyer matches for this hero.
The pick rate is buyer matches divided by all selected matches for this hero.
Both rates show their numerator and denominator. Each player match counts once per item, regardless of purchase time or build variant.
These are observed item purchase statistics. They do not measure the complete build or prove an item causes wins.
Catalogs without purchase counts show `unavailable` until regeneration.
The soul window contains the middle half of the recorded net worth values at first purchase.

Items with sufficient match evidence also select an ability in the native **IMBUE ABILITY** control.
The target needs at least 20 first purchases and more than half of the recorded imbue selections for that hero and item.
Items without sufficient evidence leave the selection empty.

The method estimates how much each item adds to the win probability in similar game states.
It then assembles a build from items that players at this rank use, tilted toward items that win more.
A test on held-out matches gives each build a confidence label: `strong`, `moderate`, or `limited`. The label pools the test with comparable builds of all heroes, because the test of one hero alone is mostly noise.
See [Build method](docs/build-method.md) for the method, the test, and the limits.

The builds do not change with the enemy heroes. A test found that melee items do not win less against Vindicta, Grey Talon, Lash, and Celeste.

The data is observational. It does not prove that an item causes a win.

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
`hero-builds.json` records the values in `rules`. The defaults are the tested rules. See [Build method](docs/build-method.md#additional-builds).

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
Installation checks the current patch, heroes, ability orders, imbues and shop items.
It checks cumulative CORE costs against the purchase targets and credits each consumed component once.
The installer checks the selected catalog again after the API requests. It holds the artifact lock until the Steam write finishes.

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

The CLI keeps analysis runs in `$XDG_STATE_HOME/deadlock-build-sync/offline/results`.
After a successful build, it removes the other runs whose name has the automatic format, such as `20261028T031941Z`.
Named runs stay. Cleanup skips active runs and runs that changed in the last hour.
Research holds a shared lock until the experiment ends.
A failed removal prints a warning and does not stop the command.

## Tracing and development

Use `--trace stages` for workflow events or `--trace calls` for instrumented calls.
`DEADLOCK_BUILD_SYNC_TRACE` accepts the same values. The CLI does not make traces by default.
Worker threads request ability orders. The main thread trace excludes those requests.

```bash
deadlock-build-sync build --trace stages
deadlock-build-sync trace-summary ~/.local/state/deadlock-build-sync/traces/RUN_ID
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup instructions.
Run `blood run deadlock.checks.main -- repository` for the shared local and CI checks.
See [AGENTS.md](AGENTS.md) for repository requirements.
