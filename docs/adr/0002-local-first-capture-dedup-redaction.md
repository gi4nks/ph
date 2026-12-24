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
- Redact secrets from captured content before storage, gated by `PhConfig::redact_secrets` (default `true`): `redact_secrets` replaces known key patterns (`sk-`, `ghp_`, `glpat-`, `xoxb-`, `AIza`) with `[REDACTED]` in hook/import/wrap adapters before `record_interaction`.
- Network access (optional Sapiens sync via `reqwest`, AI enrichment in `src/ai.rs`) is strictly optional and never blocks local capture.

## Consequences
- Positive: offline reliability, compact storage, reduced risk of leaking secrets into the local history database.
- Negative: hash-based dedup cannot detect near-duplicates; redaction rules must be maintained as secret formats evolve.
- Neutral: any future sync feature must preserve redaction guarantees end-to-end.

## Scope/Files (decision → code symbols)
- `src/db.rs` — `compute_capture_hash`, `redact_secrets`, `PhStore::record_interaction`, `HASHES_TABLE`, `Interaction.capture_hash`.
- `src/hook.rs` — `run_hook` (calls `redact_secrets` when `cfg.redact_secrets`).
- `src/importer.rs` — `import_tool`, `wrap_tool` (call `redact_secrets` when `cfg.redact_secrets`).
- `src/config.rs` — `PhConfig::redact_secrets`, `resolve_db_path` (local-first storage).
- `Cargo.toml` — `sha2`; `docs/ARCHITECTURE.md` — storage/security overview.

## Audit (2026-12-24) — partial drift on end-to-end redaction
- `PhStore::record_interaction` itself does **not** redact; callers are responsible. All three interaction adapters (`run_hook`, `import_tool`, `wrap_tool`) do redact under `cfg.redact_secrets`.
- `PhStore::add_memory` does **not** call `redact_secrets`: `main::Commands::Memory(MemoryCmd::Add)`, `main::Commands::Analyze { save }`, `mcp::handle_tool_call` (`"save_memory"`), `main::MemoryCmd::{Sync, Retry}`, and `main::Commands::Remote(RemoteCmd::Push)` can persist or transmit unredacted memory text via `sapiens::propose_memory`. Partial mitigations exist (`context::build_project_context` filters `sensitivity == "sensitive"` / `scope == "personal"`, and `ph memory add --sensitivity sensitive` skips auto-sync), but the "never persist secrets in plaintext / end-to-end redaction" guarantee is **not enforced for memories or Sapiens proposals**.