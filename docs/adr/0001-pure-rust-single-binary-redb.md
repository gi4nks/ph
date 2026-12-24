# ADR-0001: Pure-Rust single binary with embedded redb store, no C dependencies

## Status
Accepted

## Date
2025-01-01

## Context
The `ph` CLI and MCP server must be trivially installable and distributable across
developer machines (macOS, Linux) without requiring a database server, system
libraries, or build-time C toolchains. Existing tools often depend on SQLite,
LevelDB, or Python/Node runtimes, which complicate installation and create
supply-chain and portability risks.

## Decision
- Implement everything in pure Rust (`edition 2021`) and ship a single self-contained binary.
- Use `redb` (a pure-Rust embedded key-value store) as the local persistence layer instead of SQLite or any C-backed database.
- Use `rustls-tls` (via `reqwest` with default features disabled) for any network access, avoiding OpenSSL.
- Keep the dependency tree small and auditable: `clap`, `owo-colors`, `redb`, `reqwest`, `serde`, `serde_json`, `sha2`, `tokio`.

## Consequences
- Positive: single-binary distribution, no external services or C toolchain, fast and reproducible builds, reduced attack surface.
- Negative: `redb` is single-writer and less flexible than a full SQL database; complex queries must be handled in application code.
- Neutral: future storage changes would require a migration path, but the embedded-store abstraction keeps this contained.

## Scope/Files (decision → code symbols)
- `Cargo.toml` — `edition = "2021"`, dependencies `clap`, `owo-colors`, `redb`, `reqwest` (`default-features = false`, `rustls-tls`, `json`), `serde`, `serde_json`, `sha2`, `tokio`; dev-dep `tempfile`.
- `src/config.rs` — `ph_home_dir` (`PH_HOME` / `HOME/.ph`), `resolve_db_path` (`PH_DB` > `cfg.db_path` > `home/ph.redb`), `save_config_to` (`0600` on Unix), `print_version`.
- `src/db.rs` — `PhStore::open` (creates all six `redb` `TableDefinition`s: `META_TABLE`, `INTERACTIONS_TABLE`, `HASHES_TABLE`, `TOKEN_INDEX_TABLE`, `MEMORIES_TABLE`, `EMBEDDINGS_TABLE`; retries `"already open"` lock up to 60 × 25ms).
- `src/main.rs` — `Cli`, `main` (single binary entry point).
- `docs/ARCHITECTURE.md` — storage table and configuration overview.

## Audit (2026-12-24)
- Status/Decision/Consequences verified against `Cargo.toml` and `src/`: no drift. All declared paths exist; `src/ai.rs` and `src/sapiens.rs` use `reqwest` with `rustls-tls` and no OpenSSL or C-linked crate.