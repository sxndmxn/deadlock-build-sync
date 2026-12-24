# Library Documentation Index

This index covers the external libraries and tools of the workspace.

| Library | Version source | Documentation |
|---|---|---|
| Blood standard library | `toolchain` in `workspace.blood` | `blood guide std`, `blood show --docs SYMBOL`, `blood map --sig 'std.*'` |
| DuckDB engine and C interface | `packages/checks/duckdb_build.blood` (DuckDB 2.0.0) | [Engine](https://duckdb.org/docs/current/), [C interface](https://duckdb.org/docs/current/clients/c/overview) |
| libcurl | System package, 8.0 or later | [Easy interface](https://curl.se/libcurl/c/) |
| SQLFluff | `packages/checks/repository.blood` | [SQLFluff](https://docs.sqlfluff.com/) |

DuckDB extension versions follow the engine version.
Check the documentation version before you use an interface.
