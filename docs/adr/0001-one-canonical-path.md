# ADR 0001: One Canonical Path

Status: Accepted

## Law

Every golden user flow has one canonical execution path listed in [specs/golden-paths.json](../../specs/golden-paths.json).
Do not create duplicate pipelines, parallel HTTP clients, or shadow SQL write paths.

## Requirements

- Route all Deadlock API requests through `deadlock.input.DeadlockApi`.
- Store all production SQL queries under `packages/analysis/sql/` so SQLFluff checks every statement.
- Construct expected Steam presentations for `install` and `status` through `deadlock.guides.build_hero_presentation`.
- Detect duplicate managed build paths through `deadlock.steam.ManagedScan.scan`.
- Resolve backup operation kinds through `packages/steam/cache_backup.blood` and its `BackupManifest`.

## Enforcement

- The rule `canonical-api-client-boundary` rejects `JsonHttpClient` in production code outside `deadlock.input`.
- The rule `guide-network-and-process-boundary` rejects network and process access in guide code.
- The rule `no-inline-sql` rejects a text that starts a SQL statement on a table in production Blood code. It includes `CREATE TABLE`, `INSERT`, `UPDATE`, `DELETE`, and `SELECT`. Tests and the experiments in `packages/research` are exceptions.
- The test `check_golden_path_registry_and_drift_lock` verifies that every entry in `specs/golden-paths.json` maps to existing files and tests.
