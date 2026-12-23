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
- Deduplicate captured content by SHA-256 hash (via the `sha2` crate) so identical entries are stored once.
- Redact secrets from captured content before storage, so sensitive credentials never persist in the local database.
- Network access (e.g., optional sync/enrichment via `reqwest`) is strictly optional and never blocks local capture.

## Consequences
- Positive: offline reliability, compact storage, reduced risk of leaking secrets into the local history database.
- Negative: hash-based dedup cannot detect near-duplicates; redaction rules must be maintained as secret formats evolve.
- Neutral: any future sync feature must preserve redaction guarantees end-to-end.

## Scope/Files
- `src/` (capture pipeline, hashing, redaction logic)
- `Cargo.toml` (`sha2` dependency)
- `docs/ARCHITECTURE.md`