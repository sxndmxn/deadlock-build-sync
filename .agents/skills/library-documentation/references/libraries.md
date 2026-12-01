# Library Documentation Index

This index covers the 15 direct external libraries in the workspace manifests.
It includes `sha2` as a build dependency of `deadlock-analysis`.

Use `Cargo.lock` and the consuming crate's manifest to confirm package versions.
Latest API links can resolve to a newer version without changes to this index.
Check the documentation version and enabled Cargo features before using an API.

| Library | Locked direct version | Latest API documentation | Upstream source |
|---|---|---|---|
| `base64` | 0.23.1 | [API](https://docs.rs/base64/latest/base64/) | [Source](https://github.com/marshallpierce/rust-base64) |
| `chrono` | 0.4.45 | [API](https://docs.rs/chrono/latest/chrono/) | [Source](https://github.com/chronotope/chrono) |
| `clap` | 4.6.7 | [API](https://docs.rs/clap/latest/clap/) | [Source](https://github.com/clap-rs/clap) |
| `duckdb` | 1.20000.0 | [API](https://docs.rs/duckdb/latest/duckdb/) | [Source](https://github.com/duckdb/duckdb-rs) |
| `htmlize` | 1.1.0 | [API](https://docs.rs/htmlize/latest/htmlize/) | [Source](https://github.com/danielparks/htmlize) |
| `lz4_flex` | 0.14.0 | [API](https://docs.rs/lz4_flex/latest/lz4_flex/) | [Source](https://github.com/pseitz/lz4_flex) |
| `prost` | 0.14.4 | [API](https://docs.rs/prost/latest/prost/) | [Source](https://github.com/tokio-rs/prost) |
| `regex-lite` | 0.1.9 | [API](https://docs.rs/regex-lite/latest/regex_lite/) | [Source](https://github.com/rust-lang/regex) |
| `ruzstd` | 0.9.1 | [API](https://docs.rs/ruzstd/latest/ruzstd/) | [Source](https://github.com/KillingSpark/zstd-rs) |
| `serde` | 1.0.229 | [API](https://docs.rs/serde/latest/serde/) | [Source](https://github.com/serde-rs/serde) |
| `serde_json` | 1.0.151 | [API](https://docs.rs/serde_json/latest/serde_json/) | [Source](https://github.com/serde-rs/json) |
| `sha2` | 0.11.0 | [API](https://docs.rs/sha2/latest/sha2/) | [Source](https://github.com/RustCrypto/hashes) |
| `syn` | 2.0.119 | [API](https://docs.rs/syn/latest/syn/) | [Source](https://github.com/dtolnay/syn) |
| `tempfile` | 3.27.0 | [API](https://docs.rs/tempfile/latest/tempfile/) | [Source](https://github.com/Stebalien/tempfile) |
| `ureq` | 3.4.2 | [API](https://docs.rs/ureq/latest/ureq/) | [Source](https://github.com/algesten/ureq) |

## Version-Specific API Pages

Replace `latest` in the API URL with the resolved Cargo version.
Keep the Rust crate identifier at the end of the URL, including underscores for names such as `num_traits`.
For example, the locked `ureq` API is at [ureq 3.4.2](https://docs.rs/ureq/3.4.2/ureq/).
Some hosted version pages can be unavailable even when the latest page opens.
Use the matching local package source when necessary.

## Additional Upstream Guides

- [DuckDB engine documentation](https://duckdb.org/docs/current/): SQL, extensions, configuration, and execution behavior.
- [Serde guide](https://serde.rs/): serialization design, derive attributes, and custom implementations.

Rust standard library APIs follow the toolchain selected by `rust-toolchain.toml`.
Use that toolchain's local documentation when current online documentation describes a newer compiler.
