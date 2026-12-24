# Spec: Align `ph` credential precedence with env-first resolution, stop persisting secrets to `config.json` (while tolerating legacy configs), and percent-encode all Sapiens URL query values and path segments (S2, CONTEXT.md invariant 7), with matching ADR/manual/CONTEXT documentation.

- **Date**: 2026-12-24 16:41:34 +0000
- **Branch**: flow/align-credential-precedence-with-20261224
- **Status**: Completed (3/3 tasks)

## Goal

Align `ph` credential precedence with env-first resolution, stop persisting secrets to `config.json` (while tolerating legacy configs), and percent-encode all Sapiens URL query values and path segments (S2, CONTEXT.md invariant 7), with matching ADR/manual/CONTEXT documentation.

## Non-Negotiable Constraints

- Pure-Rust single binary with `redb` + `rustls` only: no C-linked crates, no external database servers, no new dependencies for URL encoding (use a small pure-Rust percent-encoding helper).
- Local-first: all core capture/recall works offline; optional Sapiens failures degrade to local-only with pending-sync state.
- Env-first credential precedence: `PH_API_KEY` > `OPENAI_API_KEY` > in-memory config; Sapiens url/token/scope resolvers keep their env-first order and `sapiens_enabled` gate on URL.
- `api_key` and `sapiens_token` must never be serialized to `config.json`; keep in-memory fields for tolerant reading of existing configs with a deprecation warning, and keep mode `0600` on `save_config_to`.
- Mandatory redaction at the `PhStore` boundary and on outgoing Sapiens JSON bodies, SHA-256 `capture_hash` dedup, and exactly five MCP tools remain intact.
- Scope limited to `src/ai.rs`, `src/config.rs`, `src/sapiens.rs`, `docs/`, `CONTEXT.md`; do not edit `PROGRESS.md`; CONTEXT.md stays under 100 lines.
- Prefer surgical `edit` changes over full-file rewrites; do not bundle a public signature/concurrency/contract change, call-site migration, and test updates in one micro-task (use the 3-step A/B/C split if one becomes necessary).
- Per-task `Verify:` uses fast targeted commands only; leave global formatting, strict clippy (`-D warnings`), full test suite, and release build to `flow complete`.
- Isolate any test state in `tempfile::tempdir` / `PH_HOME` overrides; never mutate real `~/.ph/ph.redb` or `~/.ph/config.json`.

## Tasks

- [x] **T1**: Make `resolve_api_key` env-first (`PH_API_KEY` > `OPENAI_API_KEY` > config) and rename/update `resolves_api_key_from_config_first` to `resolves_api_key_from_env_first` with isolated env var handling; add `#[serde(skip_serializing)]` to `PhConfig::api_key` and `PhConfig::sapiens_token` so neither is written to `config.json`, while deserializing legacy values tolerantly with a deprecation warning and preserving mode `0600` on `save_config_to`; add a unit test asserting serialized config contains no secret fields and legacy config still loads. | Files: `src/ai.rs`, `src/config.rs` | Verify: `cargo test --lib ai::tests && cargo test --lib config::tests`
- [x] **T2**: Add a pure-Rust percent-encoding helper (query component and URL path segment) and apply it to `scope`, `key`, `keys` (including comma-separated values), and path segments in `get_canonical_facts`, `set_canonical_fact`, `delete_canonical_fact`, and `send_json` base/path joining; add unit tests covering spaces, slashes, `&` characters, and existing mock-server request paths. | Files: `src/sapiens.rs`, `src/config.rs` | Verify: `cargo test --lib sapiens::tests && cargo test --lib config::tests`
- [x] **T3**: Write `docs/adr/0010-credential-precedence-and-url-safety.md` (English, standard ADR sections: Status, Date, Context, Decision, Consequences, Scope/Files) documenting env-first precedence, no secrets on disk, legacy config tolerance, and URL percent-encoding; update CONTEXT.md invariant 7 and `docs/ph-manual.md` (env var table and config/set guidance), keeping CONTEXT.md under 100 lines. | Files: `docs/adr/0010-credential-precedence-and-url-safety.md`, `CONTEXT.md`, `docs/ph-manual.md` | Verify: `flow context check`

## Execution Log

# Progress Log

## Goal
Align credential precedence with env-first, stop persisting secrets in config.json, and percent-encode Sapiens URL parameters (S2, CONTEXT.md invariant 7). Scope: src/ai.rs, src/config.rs, src/sapiens.rs, docs/, CONTEXT.md only; do not edit PROGRESS.md. - [ ] **T1**: Make resolve_api_key env-first (PH_API_KEY > OPENAI_API_KEY > config) and rename/update the test resolves_api_key_from_config_first to assert env-first with isolated env vars; remove api_key and sapiens_token from config.json serialization (#[serde(skip_serializing)] with tolerant read for existing configs and a deprecation warning), keeping mode 0600 on save_config_to. | Files: src/ai.rs, src/config.rs | Verify: `cargo test --lib ai::tests` - [ ] **T2**: Percent-encode scope, key, keys, and path segments in Sapiens URL construction (get_canonical_facts, set_canonical_fact, delete_canonical_fact, send_json base/path join) using pure-Rust encoding with no new C-linked dependency; add unit tests for spaces, slashes, and & characters. | Files: src/sapiens.rs, src/config.rs | Verify: `cargo test --lib sapiens::tests` - [ ] **T3**: Document env-first credential precedence, no secrets on disk, and URL encoding in ADR-0010 (English, standard sections), update CONTEXT.md invariant 7 and docs/ph-manual.md, keeping CONTEXT.md under 100 lines. | Files: docs/adr/0010-credential-precedence-and-url-safety.md, CONTEXT.md, docs/ph-manual.md | Verify: `flow context check`

Next task: done

## T1 — Make `resolve_api_key` env-first (`PH_API_KEY` > `OPENAI_API_KEY` > config) and rename/update `resolves_api_key_from_config_first` to `resolves_api_key_from_env_first` with isolated env var handling; add `#[serde(skip_serializing)]` to `PhConfig::api_key` and `PhConfig::sapiens_token` so neither is written to `config.json`, while deserializing legacy values tolerantly with a deprecation warning and preserving mode `0600` on `save_config_to`; add a unit test asserting serialized config contains no secret fields and legacy config still loads. [2026-12-24 16:38:37]
- **Verify**: `cargo test --lib ai::tests && cargo test --lib config::tests` passed (auto-verified by `flow`).

## T2 — Add a pure-Rust percent-encoding helper (query component and URL path segment) and apply it to `scope`, `key`, `keys` (including comma-separated values), and path segments in `get_canonical_facts`, `set_canonical_fact`, `delete_canonical_fact`, and `send_json` base/path joining; add unit tests covering spaces, slashes, `&` characters, and existing mock-server request paths. [2026-12-24 16:40:41]
- **Verify**: `cargo test --lib sapiens::tests && cargo test --lib config::tests` passed (auto-verified by `flow`).

## T3 — Write `docs/adr/0010-credential-precedence-and-url-safety.md` (English, standard ADR sections: Status, Date, Context, Decision, Consequences, Scope/Files) documenting env-first precedence, no secrets on disk, legacy config tolerance, and URL percent-encoding; update CONTEXT.md invariant 7 and `docs/ph-manual.md` (env var table and config/set guidance), keeping CONTEXT.md under 100 lines. [2026-12-24 16:41:31]
- **Verify**: `flow context check` passed (auto-verified by `flow`).
