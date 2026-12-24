# ADR 0003: Golden Paths Require Passing Proofs

Status: Accepted

## Law

A change to any golden user path cannot merge unless its formal specification is updated and all proofs pass.
Changes that touch no golden path and no core or guard files stay fast in local work.

## Requirements

- Every golden path in `specs/golden-paths.json` owns:
  - One formal state-machine specification (`specs/<path>/spec.json`).
  - One broken mutation config (`specs/<path>/broken.json`) proven to fail its target invariant.
  - One drift lock entry (`specs/drift-lock.json`) mapping the specification to its modeled files.
  - One end-to-end test (`e2e_<path>`) on seeded data that validates real execution traces against the specification.
  - One input-boundary fuzz test (`fuzz_<path>`) that rejects hostile inputs and accepts valid inputs.
- Paths that write to DuckDB record real database writes in tests and verify them against the formal specification.
- Core shared files and protected guard files trigger the full workspace test suite.

## Enforcement

- `blood run deadlock.checks.main -- drift-lock` fails CI when modeled code changes without a change of its `spec.json`.
- `packages/cli/golden_specs_tests.blood` runs exhaustive state-space checks and broken-config checks.
- `packages/cli/golden_e2e_tests.blood` runs the end-to-end trace conformance tests.
- `packages/cli/boundary_fuzz_tests.blood` runs all boundary fuzz tests.
- `blood run deadlock.checks.main -- selected-tests` maps changed files to only the affected golden paths, or to the full suite for core or guard edits.
- CI always runs the full suite.
