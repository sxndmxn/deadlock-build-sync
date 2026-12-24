# ADR 0004: Unbypassable Linter and Guards

Status: Accepted

## Law

Linter rules, test assertions, formal checks, and guard configurations cannot be disabled or skipped.
Every guard failure prints the concrete fix.

## Prohibited Patterns

- Lint suppression through a `blood-lint.json` file.
- Skipped tests (`@skip`).
- Unapproved SQL `noqa` directives (only `PRS` on DuckDB administration statements is permitted by `.sqlfluff`).
- Bypass options or failure masking in scripts and CI workflows (`--no-verify`, `--allow-dirty`, `--skip-checks`, `|| true`, `continue-on-error: true`, `if: false`).
- Guard weakening or unauthorized removal of protected guard files listed in `specs/golden-paths.json`.

## Enforcement

- `packages/checks/code_rules.blood` holds the rules for Blood code. The scanner in `packages/checks/source_text.blood` separates code from comments and literals.
- `blood run deadlock.checks.main -- guards` applies the rules, rejects the prohibited patterns, and validates the guard settings against weakening.
- `blood run deadlock.checks.main -- guards REF` also refuses a change of a guard file that the registry of the base commit protects.
- `blood run deadlock.checks.main -- repository` runs the vision, guard, and drift lock checks. `.github/workflows/ci.yml` runs them on every pull request, and on every push to `master`.
