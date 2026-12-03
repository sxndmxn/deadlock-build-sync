# deadlock-build-sync

[![CI](https://github.com/sxndmxn/deadlock-build-sync/actions/workflows/ci.yml/badge.svg)](https://github.com/sxndmxn/deadlock-build-sync/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

`deadlock-build-sync` makes private Deadlock builds for every hero from public match data.
The CLI installs the builds in Steam's **My Builds** on Linux.

## Install

Install Rustup.
Install a C++ compiler for bundled DuckDB.
The checkout selects the pinned Rust toolchain.

```bash
git clone https://github.com/sxndmxn/deadlock-build-sync.git
cd deadlock-build-sync
cargo install --path crates/deadlock-build-sync --locked
```

The Linux AMD64 release contains the same executable. Install the extracted executable:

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
| `restore` | Restore the latest valid installation backup. Save the current cache if it exists. |
| `trace-summary` | Show a trace summary |

Use `COMMAND --help` for options.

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
A build that tests worse than the main build is removed. When a hero has several builds, the title of its BEST build starts with `BEST`.
The BEST build is the additional build that tests best and clearly better than the main build. Without such a build, it is the main build.

Build titles use `Steam name | ability + key item` when CORE items support a clear ability focus.
Otherwise, titles name the first fully upgraded ability from the selected ability order.
Titles use only the key item when no supported ability name is available.
Titles omit hero names and stay within 50 characters.
The title states the inferred focus, and the ability panel states the upgrade order.

This description comes from a Seven build in a 1,500-match sample.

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
Both values are approximations from the held-out test: 25 percentage points for each log-odds unit. They are associations, not causes, and not the win rate of the players who follow the build.
The Markdown file explains each number in full sentences.
On a short run, almost every BEST mark is the default main build, because the test finds few clear differences.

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

DuckDB downloads ICU, DuckLake, and HTTPFS extensions if they are missing.
Before reuse, `--resume` verifies all five source JSON files against the fingerprints in the run manifest.
Missing files, changed contents, and incomplete or malformed fingerprints stop the run.
JSON spacing and object key order do not affect these fingerprints.
The first build of a run records the build tags and ability orders from the API in `raw/api-inputs.json`.
The build records ability orders for the development period separately in `raw/development-ability-inputs.json`.
A resumed run reuses the recorded inputs.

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
The directory must be absent, empty, or an earlier artifact directory with `hero-builds.json`. The CLI refuses a directory with other files.

The CLI keeps the downloaded match rows in `$XDG_STATE_HOME/deadlock-build-sync/offline/cache`, with one entry for each remote file.
Remote files do not change, so a run downloads only the files that are new since the last run.
A new patch or other rank options start a new cache and remove the old one.
You can remove the directory at any time. The next run then downloads all files again.
Concurrent runs wait for the shared cache lock during extraction.

The CLI keeps analysis runs in `$XDG_STATE_HOME/deadlock-build-sync/offline/results`.
After a successful build, it removes the other runs whose name has the automatic format, such as `20261028T031941Z`.
Runs with another name stay. Runs that another process uses, or that changed in the last hour, stay.
A failed removal prints a warning and does not stop the command.

## Tracing and development

Use `--trace stages` for workflow events or `--trace calls` for instrumented calls.
`DEADLOCK_BUILD_SYNC_TRACE` accepts the same values. The CLI does not make traces by default.
The ability order and build tag requests run on separate threads, so the call trace does not show them. The `wait_for_api` stage shows how long the main thread waits for them after its local work.

```bash
deadlock-build-sync build --trace stages
deadlock-build-sync trace-summary ~/.local/state/deadlock-build-sync/traces/RUN_ID
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup instructions.
Run `bash scripts/check_repository.sh` for the shared local and CI checks.
See [AGENTS.md](AGENTS.md) for repository requirements.
