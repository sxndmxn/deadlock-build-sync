## Summary

Describe the user-visible result and why it is needed.

## Validation

Run `blood run deadlock.checks.main -- repository`.
This command runs the Blood checker, the linter, and the safety tests.
Run `blood run deadlock.checks.main -- repository --release` for release or packaging changes.
State which checks passed, failed, or did not run.
Record fixture limitations.

## Safety

Confirm that the change preserves the Steam data safety rules.
Exclude credentials, account data, cache contents, and generated artifacts.
