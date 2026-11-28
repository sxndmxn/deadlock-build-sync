# AGENTS.md

## Language

Use ASD-STE100 Simplified Technical English for all prose you write.
This includes responses, documentation, comments, error messages, commit messages, and pull request descriptions.

- Use words with their approved meanings and parts of speech. Use established technical nouns and verbs where necessary.
- Use active voice. In descriptions, use passive voice only when the person or system that acts is unknown.
- Limit each instruction sentence to 20 words. Limit each descriptive sentence to 25 words.
- Give one instruction per sentence. Keep each paragraph about one subject.
- Use the same term for the same concept throughout the work.
- Keep words that are necessary for correct grammar and meaning.
- Do not use contractions.

## Direct statements

- State the result, action, or requirement first.
- Use literal language. Remove metaphors, idioms, decorative phrases, rhetorical questions, and promotional language.
- Do not use humor, slang, praise, or conversational filler.
- Give facts and concrete details. Identify assumptions and uncertainty when they affect the answer.
- Do not add introductions, repeated summaries, or explanations that the task does not require.
- For code requests, give the solution. Explain it only when requested or necessary to identify a material limitation.

## Names

- Use ASD-STE100 Simplified Technical English for all repository names.
- Apply this requirement to existing names and new names.
- Use precise engineering terms for every name you create or change.
- Apply these rules to files, directories, scripts, modules, functions, variables, parameters, fields, types, constants, tests, commits, and branches.
- Apply these rules to SQL tables, columns, aliases, configuration keys, workflow names, and display labels.
- Name the actual action, purpose, or content. Use the terms an engineer would use in a technical specification.
- Start action function names with a verb that identifies the operation.
- Include the data or result when the function name would otherwise be unclear.
- Use `is_`, `has_`, or `can_` for predicates when these prefixes describe the condition.
- Keep standard trait methods, constructors, accessors, and established mathematical function names.
- Do not use jokes, fashionable terms, casual abbreviations, or clever wordplay.
- Use established project terms, standard abbreviations, and the required identifier format.
- Keep exact commands, API names, and external identifiers. Do not change their technical meaning to simplify the language.
- Preserve compatibility for CLI commands, serialized field names, artifact paths, and external data formats.
- Update imports, callers, documentation, and configuration when you change a name.
- Apply these rules throughout the work. The examples do not limit their scope.

## Examples

- Name a dashboard deployment script deploy_dashboards.sh.
- Name a record validation function validate_records.
- Write “change the parameter” instead of “turn the dial.”
- Write “this requirement still applies” instead of “this point earns its keep.”

Before you finish, remove unnecessary words and replace unclear names.

Language reference: ASD-STE100.

## Project vision

`VISION.md` is the permanent, high-level anchor for the project. It states the original problem and goal.
This file, `AGENTS.md`, describes the current repository. It changes when the code changes.
Read `VISION.md` before you plan or change the project.
The owner writes `VISION.md`. Do not create, change, move, or delete it.
When a request, a change, or this file conflicts with `VISION.md`, follow `VISION.md` and report the conflict.
`scripts/check_vision.sh` fails when any commit after the first one changes `VISION.md`.

## Repository purpose

`deadlock-build-sync` is a CLI that primarily supports Linux.
It makes private builds for every active hero from public ranked match data.
Distinct build variants for the same hero are permitted. Reject duplicate hero and variant identities.
The player buys MAIN CORE items from left to right. VS WEAPON, VS SPIRIT, and VS SUSTAIN hold tested counter items. TIER 1 to TIER 4 hold situational items.
Each build states a short idea of what to play around and the confidence of its evidence.
Each additional build is tested against the main build. A build that tests worse is removed, and the BEST build of each hero with several builds has a `BEST` title.
It installs the builds under Steam's **My Builds**.
[docs/build-method.md](docs/build-method.md) describes the build method.
The main command is:

```bash
deadlock-build-sync sync
```

The command must generate, validate, back up, and install a build for every active hero.
It must not damage or discard user-owned Steam data.

## Required safety rules

- Treat Steam files as user data. Refuse writes while Deadlock is running.
- Create a backup that supports recovery before each write.
- Validate a temporary replacement before installation. Replace the destination file atomically.
- Preserve favorites, saved builds, selected builds, and unrelated private builds.
  Update only entries with the managed marker.
- Keep description generation separate from Steam data writes.
  Use deterministic code for data collection, fingerprints, validation, serialization, installation, and description generation.
  Do not use models for these operations.
- Support description text with the build data.
  Use the key ability, key item, purchase net worth, rank cohort, patch, and evaluation.
  Do not invent mechanics. Do not state that analytics prove causation.
- Make a build for every active hero. Show weak evidence as `limited` confidence. Do not skip a hero to hide weak evidence.
- Reject stale or malformed artifacts. Do not weaken validators to accept a generated response.
- Keep `sync` safe to repeat. Reuse artifacts with compatible fingerprints.
  Make managed build updates idempotent.

## Architecture boundaries

- Follow the crate ownership rules below and the import boundaries in [arch-lint.toml](arch-lint.toml).
  Review ownership and dependency direction before changing a boundary.
- `deadlock-data` owns shared validation, fingerprints, ranks, traces, and artifact writes.
- `deadlock-input` owns synchronous API access.
- `deadlock-guides` owns the hero build artifact, descriptions, ability order selection, build tags, and the Steam presentation.
- `deadlock-analysis` owns DuckDB extraction, item effect estimation, build assembly, and held-out evaluation.
  It cannot import Steam storage.
- `deadlock-steam` owns KV3, protobuf, cache installation, and recovery.
  Errors in this crate can damage user data.
- `deadlock-build-sync` controls workflows through the library interfaces.
  Keep `sync` simple to use without arguments.
- Reject cyclic crate and module dependencies.
- Enforce the import boundaries in `arch-lint.toml` through the complete local gate.
  Keep Arch-lint warnings at zero.
- Use a dependency only when its scope, maintenance, and implementation benefit justify its cost.
  Do not add a VDF package for the local account-name lookup.

## Verification and release requirements

- Use the documented Cargo workflow and pinned Rust toolchain.
  SQLFluff runs separately through `uvx`.
  This repository has no Node package workflow.
- Use explicit columns in every SELECT projection, including CTEs and subqueries.
  Do not use `SELECT *`, qualified wildcards, or wildcard `EXCLUDE` and `REPLACE` projections.
  Use native `COPY table TO` statements for whole-table exports.
  `COUNT(*)` and arithmetic multiplication remain permitted.
  Enforce the projection ban through the documented SQLFluff parse check.
- Use synchronous code. Do not add async functions, async blocks, await expressions, or asynchronous runtimes.
- Forbid unsafe repository code and treat warnings as errors.
  Keep Clippy `all`, `pedantic`, and `nursery` findings at zero.
  Keep cognitive complexity at or below 21.
- Identify the checks you ran in pull request verification notes.
  State which checks passed, failed, or did not run.
  Fixture validation does not certify live builds.
- Do not add unit tests until the user requests them.
  Verify correctness and safety changes with isolated executable checks and existing reference fixtures.
  Link the owning crate in executable checks. Use the standard Rust module layout.
- Run formatting, strict Clippy, Arch-lint, Rust code analysis, SQLFluff, documentation, dependency, and default-build checks before delivery.
  Run `bash scripts/check_repository.sh` with the tools documented in [CONTRIBUTING.md](CONTRIBUTING.md).
  CI runs the same script with `--release`.
- For packaging changes, inspect the release archive outside the source checkout.
  Run a smoke check on its executable outside the source checkout.
- Do not run a live Steam sync without explicit user authorization.
  After a live run, report the artifact directory, cache path, backup path, created and updated counts, and skipped heroes.
