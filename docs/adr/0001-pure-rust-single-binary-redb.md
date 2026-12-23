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

## Scope/Files
- `Cargo.toml` (dependency choices, no C-linked crates)
- `src/` (all application code)
- `docs/ARCHITECTURE.md`