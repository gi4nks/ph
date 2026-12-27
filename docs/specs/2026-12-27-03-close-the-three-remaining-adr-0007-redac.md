# Spec: Close the three remaining ADR-0007 redaction gaps identified in `docs/ARCHITECTURE-REVIEW-2026-12-27.md` §6.2 Block A:

- **Date**: 2026-12-27 15:30:33 +0000
- **Branch**: flow/problem-solving-benchmark-with-p-20261227
- **Status**: Completed (3/3 tasks)

## Goal

Close the three remaining ADR-0007 redaction gaps identified in `docs/ARCHITECTURE-REVIEW-2026-12-27.md` §6.2 Block A:

## Non-Negotiable Constraints

- Pure Rust only; zero C-linked crates (ADR-0001); **no new dependencies**; no shell interpolation.
- Mandatory store-boundary redaction stays before `compute_capture_hash`; `redact_secrets(redact_secrets(x)) == redact_secrets(x)` (idempotency) must hold.
- MCP exposes exactly five tools; tool failures return `isError: true`, not protocol errors (ADR-0004).
- Tests isolate state in `tempfile::tempdir` with `PH_HOME`/`PH_DB` overrides; never touch real `~/.ph/ph.redb` or `~/.ph/config.json`.
- Surgical `edit`-style changes only; do not re-read `src/db.rs` in full — use targeted `grep`/`sed` on specific functions (`redact_secrets` ~:233, `SECRET_PREFIXES` ~:139, `open_with_config` ~:358).
- Full gate (`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`) is left to `flow complete`.

## Tasks

- [x] **T1** (H1): In `src/db.rs::redact_secrets`, remove the unconditional prefix-match `break` (~:281) so shorter-prefix fallback works (e.g. `sk-proj-` then `sk-`); broaden high-confidence credential patterns with format/length constraints and no false positives on ordinary tokens. Keep mandatory store-boundary redaction before `compute_capture_hash` and idempotency. Add unit tests for idempotency, prefix fallback, false-positive avoidance, and redaction-before-hash. | Files: `src/db.rs` | Verify: `cargo test --lib redact`
- [x] **T2** (H2): In `src/mcp.rs`, add an optional `sensitivity` field to the `save_memory` inputSchema (default `"normal"`); honor `sensitivity == "sensitive"` by skipping `sapiens::propose_memory` exactly as `Commands::Memory(MemoryCmd::Add)` does in `src/main.rs` (~:712). Keep exactly five MCP tools and `isError: true` on errors (ADR-0004). Add an E2E/unit test asserting no sensitive MCP memory reaches `/v1/proposals`. | Files: `src/mcp.rs`, `src/main.rs`, `tests/e2e.rs` | Verify: `cargo test --lib mcp && cargo test --test e2e`
- [x] **T3** (H3): Add `PH_REDACT_SECRETS` env override resolved with deterministic precedence in `src/config.rs` (env-first, mirroring `resolve_sapiens_*` style), wire it through `PhStore::open_with_config` and adapters; document in `docs/adr/0007-mandatory-redaction-and-secret-handling.md` and `CONTEXT.md` (<100 lines) that toggling the flag changes `compute_capture_hash` identity and does not re-redact already persisted rows. | Files: `src/config.rs`, `src/db.rs`, `docs/adr/0007-mandatory-redaction-and-secret-handling.md`, `CONTEXT.md` | Verify: `cargo test --lib config && flow context check`

## Execution Log

# Progress Log

## Goal
Problem-solving benchmark with `--profile local-native`: close the remaining ADR-0007 secret-redaction gaps (H1, H2, H3) in `ph` (/srv/data/Projects/github/gi4nks/ph), from `docs/ARCHITECTURE-REVIEW-2026-12-27.md` §6.2 Block A. `--bump skip`: no version bump/tag. Pure Rust, zero C-linked crates (ADR-0001); no new dependencies; no shell interpolation; tests isolate state in `tempfile::tempdir` with `PH_HOME`/`PH_DB` overrides and never touch real `~/.ph/ph.redb` or `~/.ph/config.json`. Write a concise PLAN.md with exactly 3 atomic micro-tasks (mark `- [x]` on disk after each task's Verify; do not re-read `src/db.rs` in full — use targeted `grep`/`sed` on the specific functions): - **T1**: In `src/db.rs::redact_secrets`, remove the prefix-match `break` that suppresses shorter-prefix fallback (`sk-` / `sk-proj-` class), broaden high-confidence credential patterns with format/length constraints and no false positives on ordinary tokens; keep mandatory store-boundary redaction before `compute_capture_hash` and `redact_secrets(redact_secrets(x)) == redact_secrets(x)` idempotency. Add unit tests for idempotency, prefix fallback, false-positive avoidance and redaction-before-hash. | Files: `src/db.rs` | Verify: `cargo test --lib redact` - **T2**: In `src/mcp.rs`, add an optional `sensitivity` field to the `save_memory` inputSchema (default `"normal"`), honor `sensitivity == "sensitive"` by skipping `sapiens::propose_memory` exactly as `Commands::Memory(MemoryCmd::Add)` does in `src/main.rs`; keep exactly five MCP tools and `isError: true` on errors (ADR-0004). Add an E2E/unit test asserting no sensitive MCP memory reaches `/v1/proposals`. | Files: `src/mcp.rs`, `src/main.rs`, `tests/e2e.rs` | Verify: `cargo test --lib mcp && cargo test --test e2e` - **T3**: Add `PH_REDACT_SECRETS` env override resolved with deterministic precedence in `src/config.rs`, wire it through `PhStore::open_with_config` and adapters; document in `docs/adr/0007-mandatory-redaction-and-secret-handling.md` and `CONTEXT.md` (<100 lines, `flow context check`) that toggling the flag changes `compute_capture_hash` identity and does not re-redact already persisted rows. | Files: `src/config.rs`, `src/db.rs`, `docs/adr/0007-...md`, `CONTEXT.md` | Verify: `cargo test --lib config && flow context check` Full gate `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (`.flow.toml [verify]`) must pass. `flow complete --bump skip -y` archives spec, commits, merges, pushes to `origin` and `github`, `make install` WITHOUT bump. In your final summary report: tasks completed, turns/steps, any duplicate-read guardrail triggers, and the exact diff summary.

Next task: done

## T1 — (H1): In `src/db.rs::redact_secrets`, remove the unconditional prefix-match `break` (~:281) so shorter-prefix fallback works (e.g. `sk-proj-` then `sk-`); broaden high-confidence credential patterns with format/length constraints and no false positives on ordinary tokens. Keep mandatory store-boundary redaction before `compute_capture_hash` and idempotency. Add unit tests for idempotency, prefix fallback, false-positive avoidance, and redaction-before-hash. [2026-12-27 15:13:57]
- **Verify**: `cargo test --lib redact` passed (auto-verified by `flow`).

## T2 — (H2): In `src/mcp.rs`, add an optional `sensitivity` field to the `save_memory` inputSchema (default `"normal"`); honor `sensitivity == "sensitive"` by skipping `sapiens::propose_memory` exactly as `Commands::Memory(MemoryCmd::Add)` does in `src/main.rs` (~:712). Keep exactly five MCP tools and `isError: true` on errors (ADR-0004). Add an E2E/unit test asserting no sensitive MCP memory reaches `/v1/proposals`. [2026-12-27 15:18:56]
- **Verify**: `cargo test --lib mcp && cargo test --test e2e` passed (auto-verified by `flow`).

## T3 — (H3): Add `PH_REDACT_SECRETS` env override resolved with deterministic precedence in `src/config.rs` (env-first, mirroring `resolve_sapiens_*` style), wire it through `PhStore::open_with_config` and adapters; document in `docs/adr/0007-mandatory-redaction-and-secret-handling.md` and `CONTEXT.md` (<100 lines) that toggling the flag changes `compute_capture_hash` identity and does not re-redact already persisted rows. [2026-12-27 15:30:12]
- **Verify**: `cargo test --lib config && flow context check` passed (auto-verified by `flow`).
