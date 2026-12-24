# Spec: Make concurrent hook captures durable and observable: replace the brittle redb open busy-wait with bounded backoff + jitter, remove silent error discarding in hook capture paths with `PH_DEBUG`-gated diagnostics, preserve Sapiens failure details with retry/backoff, and expose capture/sync health counters plus an ADR documenting the concurrency model.

- **Date**: 2026-12-24 16:56:21 +0000
- **Branch**: flow/make-concurrent-hook-captures-du-20261224
- **Status**: Completed (6/6 tasks)

## Goal

Make concurrent hook captures durable and observable: replace the brittle redb open busy-wait with bounded backoff + jitter, remove silent error discarding in hook capture paths with `PH_DEBUG`-gated diagnostics, preserve Sapiens failure details with retry/backoff, and expose capture/sync health counters plus an ADR documenting the concurrency model.

## Non-Negotiable Constraints

- Pure-Rust single binary: `redb` embedded store only, no C-linked crates, no SQLite, no external DB servers; keep `cargo fmt` and `cargo clippy --all-targets -- -D warnings` clean (verified at `flow complete`, not per task).
- Local-first: capture must work offline; Sapiens failures degrade to `pending` queue and never drop data or secrets (ADR-0002, ADR-0005, ADR-0007, ADR-0010).
- Keep mandatory redaction at the `PhStore` boundary and recursive redaction of outgoing Sapiens JSON; keep MCP at exactly five tools.
- Scope only: `src/db.rs`, `src/main.rs`, `src/sapiens.rs`, `hooks/*/ph-hook.sh`, `hooks/opencode/ph-plugin.ts`, `docs/adr/`, `CONTEXT.md`; never edit `PROGRESS.md` or application code outside this scope.
- Prefer surgical `edit` operations; preserve hook compatibility (detached fire-and-forget, POSIX `sh` for gemini/agy, stdout protocol output for codex/agy) and keep `CONTEXT.md` under 100 lines / 2000 tokens when adding ADR-0008.
- Per-task `Verify:` commands are fast and targeted (type-check the task's own typed files); leave global lint, formatting, and full test suite to `flow complete`.

## Tasks

- [x] **T1**: Replace the string-matched 60x25ms busy-wait in `PhStore::open_with_redaction` with exponential backoff plus jitter over a longer bounded window (retrying redb `Database::create` lock contention/"already open" and retaining the real last error), and make `Commands::Hook` in `src/main.rs` emit a clear non-zero stderr diagnostic on open/capture failure (with `PH_DEBUG` detail) instead of swallowing it; add a unit test in `db::tests` for the open-retry path. | Files: src/db.rs, src/main.rs | Verify: `cargo check --bins && cargo test --lib db::tests`
- [x] **T2**: Update `hooks/claude/ph-hook.sh`, `hooks/codex/ph-hook.sh`, and `hooks/opencode/ph-plugin.ts` to stop blind stderr discarding (`>/dev/null 2>&1`, ignored child stderr/error handler): keep detached fire-and-forget execution and stdout protocol output, emit structured diagnostics only when `PH_DEBUG` is set, and propagate non-zero `ph` exit in debug mode. | Files: hooks/claude/ph-hook.sh, hooks/codex/ph-hook.sh, hooks/opencode/ph-plugin.ts | Verify: `bash -n hooks/claude/ph-hook.sh && bash -n hooks/codex/ph-hook.sh && node --experimental-strip-types --check hooks/opencode/ph-plugin.ts`
- [x] **T3**: Apply the same `PH_DEBUG`-gated diagnostics to `hooks/gemini/ph-hook.sh` and `hooks/agy/ph-hook.sh`, preserving detached execution, stdout protocol output, and POSIX `sh` compatibility. | Files: hooks/gemini/ph-hook.sh, hooks/agy/ph-hook.sh | Verify: `sh -n hooks/gemini/ph-hook.sh && sh -n hooks/agy/ph-hook.sh`
- [x] **T4**: In `src/sapiens.rs` only, add retry with exponential backoff (up to 3 attempts) on Sapiens HTTP 5xx and request timeouts inside `send_json`; do not edit other files. | Files: src/sapiens.rs | Verify: `cargo test --lib sapiens::tests`
- [x] **T4b**: In `src/main.rs`, preserve the real error detail when transitioning memories to `pending` (no `Err(_) => "pending"`), wire `record_dropped_capture` and `record_sync_failure` from `src/db.rs` into hook/sync failure paths and expose `dropped_captures` and `sync_failures` in `ph status` plus `PH_DEBUG` stderr diagnostics. Keep the existing counter implementation and its unit test in `src/db.rs`. | Files: src/main.rs, src/db.rs | Verify: `cargo test --lib db::tests::records_dropped_capture_and_sync_failure_counters_in_meta`
- [x] **T5**: Write `docs/adr/0008-concurrency-durability-and-scale.md` (English, standard ADR sections: Status, Date, Context, Decision, Consequences) documenting the redb single-writer concurrency model, hook capture durability, and observability counters; add its ADR index entry to `CONTEXT.md` while staying under 100 lines. | Files: docs/adr/0008-concurrency-durability-and-scale.md, CONTEXT.md | Verify: `flow context check`

## Execution Log

# Progress Log

## Goal
Make concurrent hook captures durable and observable: retry redb open with jitter, remove silent error discarding, add PH_DEBUG diagnostics and Sapiens retry/backoff (S3, S5). Scope: src/db.rs, src/main.rs, src/sapiens.rs, hooks/*/ph-hook.sh, hooks/opencode/ph-plugin.ts, docs/adr/, CONTEXT.md only; do not edit PROGRESS.md. - [ ] **T1**: Replace the string-matched 60x25ms busy-wait in PhStore::open with backoff plus jitter and a longer bounded window, and make Commands::Hook exit non-zero with a clear stderr diagnostic when capture fails instead of swallowing the error; add a unit test for the open-retry path. | Files: src/db.rs, src/main.rs | Verify: `cargo test --lib db::tests` - [ ] **T2**: Update hooks/claude/ph-hook.sh and hooks/codex/ph-hook.sh to stop blind stderr discarding: keep detached fire-and-forget execution but emit structured diagnostics only when PH_DEBUG is set, and propagate non-zero ph exit in debug mode. | Files: hooks/claude/ph-hook.sh, hooks/codex/ph-hook.sh | Verify: `bash -n hooks/claude/ph-hook.sh && bash -n hooks/codex/ph-hook.sh` - [ ] **T3**: Apply the same PH_DEBUG-gated diagnostics to hooks/gemini/ph-hook.sh and hooks/agy/ph-hook.sh, keeping detached execution and POSIX sh compatibility. | Files: hooks/gemini/ph-hook.sh, hooks/agy/ph-hook.sh | Verify: `bash -n hooks/gemini/ph-hook.sh && bash -n hooks/agy/ph-hook.sh` - [ ] **T4**: Add retry with exponential backoff on Sapiens 5xx and timeouts, preserve error detail on pending transitions instead of Err(_) -> "pending", and record dropped_captures and sync_failures counters in META_TABLE exposed by ph status plus PH_DEBUG stderr diagnostics. | Files: src/main.rs, src/sapiens.rs, src/db.rs | Verify: `cargo test --test e2e e2e_sapiens_offline_queues_pending_and_handles_missing_ids` - [ ] **T5**: Write ADR-0008 (English, standard sections) documenting the redb single-writer concurrency model, hook capture durability, and observability counters; add it to CONTEXT.md under 100 lines. | Files: docs/adr/0008-concurrency-durability-and-scale.md, CONTEXT.md | Verify: `flow context check`

Next task: done

## T1 — Replace the string-matched 60x25ms busy-wait in `PhStore::open_with_redaction` with exponential backoff plus jitter over a longer bounded window (retrying redb `Database::create` lock contention/"already open" and retaining the real last error), and make `Commands::Hook` in `src/main.rs` emit a clear non-zero stderr diagnostic on open/capture failure (with `PH_DEBUG` detail) instead of swallowing it; add a unit test in `db::tests` for the open-retry path. [2026-12-24 16:45:34]
- **Verify**: `cargo check --bins && cargo test --lib db::tests` passed (auto-verified by `flow`).

## T2 — Update `hooks/claude/ph-hook.sh`, `hooks/codex/ph-hook.sh`, and `hooks/opencode/ph-plugin.ts` to stop blind stderr discarding (`>/dev/null 2>&1`, ignored child stderr/error handler): keep detached fire-and-forget execution and stdout protocol output, emit structured diagnostics only when `PH_DEBUG` is set, and propagate non-zero `ph` exit in debug mode. [2026-12-24 16:49:53]
- **Verify**: `bash -n hooks/claude/ph-hook.sh && bash -n hooks/codex/ph-hook.sh && node --experimental-strip-types --check hooks/opencode/ph-plugin.ts` passed (auto-verified by `flow`).

## T3 — Apply the same `PH_DEBUG`-gated diagnostics to `hooks/gemini/ph-hook.sh` and `hooks/agy/ph-hook.sh`, preserving detached execution, stdout protocol output, and POSIX `sh` compatibility. [2026-12-24 16:50:22]
- **Verify**: `sh -n hooks/gemini/ph-hook.sh && sh -n hooks/agy/ph-hook.sh` passed (auto-verified by `flow`).

## T4 — Add retry with exponential backoff on Sapiens 5xx and timeouts in `src/sapiens.rs`, preserve error detail when transitioning memories to `pending` in `src/main.rs` (no `Err(_) => "pending"`), and record `dropped_captures` and `sync_failures` counters in `META_TABLE` exposed by `ph status` with `PH_DEBUG` stderr diagnostics. [2026-12-24 16:50:55]
- **Guardrail**: Stopped step: guardrail abort after 2 retries: tool-call loop detected: 'read' repeated 4x without edits. Split this task before resuming.

## HANDOFF [2026-12-24 16:50:55]
- **Reason**: guardrail abort: tool-call loop detected: 'read' repeated 4x without edits
- **Completed tasks**: 3
- **Remaining tasks**: 2
- **Last verify**: passed: `sh -n hooks/gemini/ph-hook.sh && sh -n hooks/agy/ph-hook.sh`
- **Modified files**: PLAN.md, PROGRESS.md
- [ ] T4: Add retry with exponential backoff on Sapiens 5xx and timeouts in `src/sapiens.rs`, preserve error detail when transitioning memories to `pending` in `src/main.rs` (no `Err(_) => "pending"`), and record `dropped_captures` and `sync_failures` counters in `META_TABLE` exposed by `ph status` with `PH_DEBUG` stderr diagnostics.
- [ ] T5: Write `docs/adr/0008-concurrency-durability-and-scale.md` (English, standard ADR sections: Status, Date, Context, Decision, Consequences) documenting the redb single-writer concurrency model, hook capture durability, and observability counters; add its ADR index entry to `CONTEXT.md` while staying under 100 lines.

## T4 — In `src/sapiens.rs` only, add retry with exponential backoff (up to 3 attempts) on Sapiens HTTP 5xx and request timeouts inside `send_json`; do not edit other files. [2026-12-24 16:53:55]
- **Verify**: `cargo test --lib sapiens::tests` passed (auto-verified by `flow`).

## T4b — In `src/main.rs`, preserve the real error detail when transitioning memories to `pending` (no `Err(_) => "pending"`), wire `record_dropped_capture` and `record_sync_failure` from `src/db.rs` into hook/sync failure paths and expose `dropped_captures` and `sync_failures` in `ph status` plus `PH_DEBUG` stderr diagnostics. Keep the existing counter implementation and its unit test in `src/db.rs`. [2026-12-24 16:55:40]
- **Verify**: `cargo test --lib db::tests::records_dropped_capture_and_sync_failure_counters_in_meta` passed (auto-verified by `flow`).

## T5 — Write `docs/adr/0008-concurrency-durability-and-scale.md` (English, standard ADR sections: Status, Date, Context, Decision, Consequences) documenting the redb single-writer concurrency model, hook capture durability, and observability counters; add its ADR index entry to `CONTEXT.md` while staying under 100 lines. [2026-12-24 16:56:18]
- **Verify**: `flow context check` passed (auto-verified by `flow`).
