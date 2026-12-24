# ADR 0002: One Owner Per Concept

Status: Accepted

## Law

Every domain concept, data primitive, and storage boundary has one owning package and module.
All code in the repository is Blood or DuckDB SQL. The code stays synchronous.

## Ownership Map

- `deadlock.data`: shared errors, canonical JSON, SHA-256 fingerprints, ranks, timestamps, traces, limited reads, directory synchronization, state paths, and atomic writes.
- `deadlock.input`: synchronous Deadlock HTTP API access, patch feed parsing, and active hero or shop item predicates.
- `deadlock.curl`: the HTTPS transport through libcurl.
- `deadlock.guides`: hero build catalog schema and validation, ability order, ability focus, tags, titles, and Steam presentation.
- `deadlock.duckdb`: the DuckDB C interface, bound parameters, and result rows.
- `deadlock.analysis`: DuckDB extraction, item effect estimation, build assembly, variant selection, counter testing, imbue asset rules, and held-out evaluation.
- `deadlock.steam`: KV3 and protobuf codecs, Deadlock process inspection, cache discovery, planning, backup, atomic installation, and restoration.
- `deadlock.cli`: CLI parsing, workflow orchestration, artifact directory transactions, Markdown export, freshness reports, and trace summaries.
- `deadlock.research`: the experiments of the research log.
- `deadlock.checks`: the repository checks, the DuckDB build, and the release archive.

## Enforcement

- The `package.blood` manifests define acyclic dependencies and capabilities. The compiler checks both.
- `blood run deadlock.checks.main -- guards` rejects packages from outside the workspace, so no asynchronous runtime can enter the program.
- The rule `c-interface-boundary` permits C interface declarations and raw memory only in `deadlock.curl`, `deadlock.duckdb`, and `deadlock.steam`.
- The rules `analysis-no-steam-storage` and `guide-network-and-process-boundary` enforce the package boundaries.
- The guards reject files of other implementation languages. `scripts/install_blood.sh` is a shell script, because it runs before the Blood compiler exists.

Blood has no asynchronous functions. For this reason, no rule searches for them. Bounded worker tasks remain permitted for independent work.
