# deadlock-build-sync

[![CI](https://github.com/sxndmxn/deadlock-build-sync/actions/workflows/ci.yml/badge.svg)](https://github.com/sxndmxn/deadlock-build-sync/actions/workflows/ci.yml)
[![Written in Blood](https://img.shields.io/badge/written_in-Blood-b3202a.svg)](https://github.com/anomalyco/blood)
[![License: MIT](https://img.shields.io/badge/license-MIT-3b302b.svg)](LICENSE)

**One command makes a Deadlock build for every hero from ranked matches and puts it in your Steam builds.**

```bash
deadlock-build-sync sync
```

![Example build for Seven with 13 core items in purchase order, counter items, situational items, and ability order](docs/images/example-build.svg)

Buy the MAIN CORE items from left to right at the shown net worth. Use the other panels when the match needs them.
The program names a key ability and a key item for each build. It also shows how strong the evidence is.

The small percentages are the win rates of players who bought each item.
The rate in the title covers players who owned at least half of the core at 20 minutes. It is not a predicted win rate.
[How to read a build](docs/reading-builds.md) explains each panel and number.

## Install

The program runs on Linux with an x86-64-v3 processor. Install these tools first:

- [Blood](https://github.com/anomalyco/blood), in the version that `workspace.blood` pins
- Clang 16 or later, and a C++ compiler
- The libcurl development files

Then build the program:

```bash
git clone https://github.com/sxndmxn/deadlock-build-sync.git
cd deadlock-build-sync
blood run deadlock.checks.main -- build-duckdb
mkdir -p ~/.local/bin
blood build deadlock.cli.main -o ~/.local/bin/deadlock-build-sync
```

The `build-duckdb` step compiles DuckDB once. It takes about 3 minutes on 10 processor cores.

## Use

1. Close Deadlock.
2. Run `deadlock-build-sync sync`.
3. Start Deadlock and open **My Builds**.

The first sync takes a few minutes. Later syncs download only new match data.
Sync again a few days after a patch, because more matches give better builds.

| Command | Purpose |
| --- | --- |
| `sync` | Make all builds and install them |
| `build` | Make all builds without a change to Steam |
| `install` | Install the builds that `build` made |
| `status` | Show whether a new sync is necessary |
| `restore` | Put the last Steam backup back |
| `trace-summary` | Show where a run spent its time |

Add `--help` to a command for its options, or read the [command reference](docs/reference.md).

## Your Steam data

- The program makes a verified backup before each write.
- It changes only the builds that it made. Your favorites and other builds stay.
- It does not write while Deadlock runs.
- It puts the original cache back if an installation fails.

Run `deadlock-build-sync restore` to undo the last installation.
Read [Steam cache backup and recovery](docs/steam-cache.md) for older backups and interrupted writes.

## How it works

1. **Collect:** read the ranked matches of the current patch from the [Deadlock API](https://deadlock-api.com).
2. **Estimate:** compare similar game states to find how much each item adds to the chance to win.
3. **Assemble:** make a main build and up to two additional builds for each hero.
4. **Test:** try each build on matches that the model did not see. Remove an additional build that tests worse than the main build.

A star `★` marks the recommended build of each hero.
The data shows what winning players buy. It does not prove that an item causes a win.
[Build method](docs/build-method.md) gives the full method, its tests, and its limits.

## Documentation

| Page | Content |
| --- | --- |
| [How to read a build](docs/reading-builds.md) | Panels, titles, descriptions, and item numbers |
| [Command reference](docs/reference.md) | Options, exit codes, files, and traces |
| [Steam cache backup and recovery](docs/steam-cache.md) | Backups, restore, and manual recovery |
| [Build method](docs/build-method.md) | Statistics, tests, and limits |
| [Architecture](docs/architecture.md) | Packages and command flows |
| [Contributing](CONTRIBUTING.md) | Development setup and checks |

## License

[MIT](LICENSE). This project has no connection to Valve.
