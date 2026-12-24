# ADR-0002: Local-first capture with SHA-256 dedup and secret redaction

## Status
Accepted

## Date
2025-01-01

## Context
`ph` captures AI coding session history and project memories. Captured content
often includes secrets (API keys, tokens) and large volumes of repetitive data.
Users need capture to work fully offline, without duplicates, and without
persisting sensitive material in plaintext.

## Decision
- Local-first: all capture and recall operates against the local `redb` store; no cloud dependency is required for core functionality.
- Deduplicate captured content by SHA-256 hash (`compute_capture_hash` via `sha2`, over `tool\0workdir\0prompt\0response`) so identical entries are stored once via the `HASHES_TABLE` lookup in `PhStore::record_interaction`.
- Redact secrets from captured content before storage, gated by `PhConfig::redact_secrets` (default `true`): `redact_secrets` replaces known credential patterns with `[REDACTED]` at the `PhStore` boundary, before hashing and persistence (see [ADR-0007](0007-mandatory-redaction-and-secret-handling.md) for patterns and enforcement details).
- Network access (optional Sapiens sync via `reqwest`, AI enrichment in `src/ai.rs`) is strictly optional and never blocks local capture.

## Consequences
- Positive: offline reliability, compact storage, reduced risk of leaking secrets into the local history database.
- Negative: hash-based dedup cannot detect near-duplicates; redaction rules must be maintained as secret formats evolve.
- Neutral: any future sync feature must preserve redaction guarantees end-to-end.

## Scope/Files (decision → code symbols)
- `src/db.rs` — `compute_capture_hash`, `redact_secrets`, `PhStore::record_interaction`, `PhStore::add_memory`, `HASHES_TABLE`, `Interaction.capture_hash`.
- `src/hook.rs` — `run_hook`; `src/importer.rs` — `import_tool`, `wrap_tool` (idempotent adapter-level redaction).
- `src/config.rs` — `PhConfig::redact_secrets`, `resolve_db_path` (local-first storage).
- `Cargo.toml` — `sha2`; `docs/ARCHITECTURE.md` — storage/security overview.

## Redaction enforcement
Mandatory store-boundary redaction, extended secret patterns, idempotency, and
remote payload defense in depth are specified in
[ADR-0007](0007-mandatory-redaction-and-secret-handling.md).