# Architecture Decision Records

These four records state the base laws of `deadlock-build-sync`.
Automated rules and CI checks enforce every law.

| ADR | Law | Enforcement |
| --- | --- | --- |
| [0001](0001-one-canonical-path.md) | One canonical path per golden flow | `specs/golden-paths.json`, `packages/checks/code_rules.blood`, `guards` |
| [0002](0002-one-owner-per-concept.md) | One owner per concept, and synchronous Blood code | `package.blood` manifests, `packages/checks/code_rules.blood`, `guards` |
| [0003](0003-golden-paths-require-passing-proofs.md) | Golden paths change only with passing proofs and spec updates | `specs/drift-lock.json`, `drift-lock`, `selected-tests`, the golden path tests |
| [0004](0004-unbypassable-linter-and-guards.md) | Linter and guards are unbypassable | `packages/checks/guards.blood`, `guards`, `repository`, `.github/workflows/ci.yml` |

`guards`, `drift-lock`, `selected-tests`, and `repository` are commands of `blood run deadlock.checks.main --`.
