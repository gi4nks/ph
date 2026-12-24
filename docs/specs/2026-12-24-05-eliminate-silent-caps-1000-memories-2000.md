# Spec: Eliminate silent caps (1000 memories / 2000 interactions), repeated per-token postings JSON rewrites, and orphaned index/embedding rows after cleanup in `PhStore`, and document the scale policy (S4).

- **Date**: 2026-12-24 17:08:35 +0000
- **Branch**: flow/eliminate-silent-caps-repeated-p-20261224
- **Status**: Completed (5/5 tasks)

## Goal

Eliminate silent caps (1000 memories / 2000 interactions), repeated per-token postings JSON rewrites, and orphaned index/embedding rows after cleanup in `PhStore`, and document the scale policy (S4).

## Non-Negotiable Constraints

- Pure-Rust single binary: `redb` embedded store only, no C-linked crates, no SQLite, no external DB servers; keep `cargo fmt` and `cargo clippy --all-targets -- -D warnings` clean (verified at `flow complete`, not per task).
- `src/db.rs` is ~1200 lines: to avoid the `read`×4-without-edits guardrail, use `grep -n` on exact function names first and issue **at most 2 `read` calls for `src/db.rs` per turn**, then apply surgical `edit` calls. Never read unrelated large files in bulk.
- Preserve backward compatibility: existing `search_memories`, `pending_memories`, `list_sessions`, and CLI positional `limit` defaults keep working; expose explicit paging and truncation signals instead of silent caps.
- Keep mandatory redaction at the `PhStore` boundary, MCP at exactly five tools, and `CONTEXT.md` under 100 lines / 2000 tokens.
- Scope only: `src/db.rs`, `src/mcp.rs`, `src/main.rs`, `tests/e2e.rs`, `docs/adr/0008-concurrency-durability-and-scale.md`, `CONTEXT.md`; never edit `PROGRESS.md`.
- Per-task `Verify:` commands are fast and targeted; leave global lint, formatting, and full test suite to `flow complete`.

## Tasks

- [x] **T1**: In `src/db.rs`, keep the already present `Page<T>`, `page_from_all`, and `list_recent_page`; add `list_memories_page(project_filter, limit, offset)` and `pending_memories_page(limit, offset)` returning `Page<MemoryRecord>` with `total_scanned`, `truncated`, and `next_offset`, removing the hidden 1000 cap from the paginated paths; make `pending_memories` delegate to `pending_memories_page` with the legacy 1000 cap. Add a unit test asserting `truncated` and paging past 1000 memories. | Files: src/db.rs | Verify: `cargo test --lib db::tests::manages_memories_forget_restore_and_sync_status`
- [x] **T2**: In `src/db.rs`, add `search_memories_page(query, limit, offset)` and `list_sessions_page(limit, offset)` returning `Page<_>` with no hidden caps; make `search_memories` and `list_sessions` delegate to them using the legacy defaults (1000/2000) so existing callers stay compatible; add unit tests for truncation reporting. | Files: src/db.rs | Verify: `cargo test --lib db::tests`
- [x] **T3**: In `src/db.rs`, batch all distinct token postings for one record into a single read/modify/write pass in `record_interaction` (no repeated full-list re-read/re-serialize per token), and extend `cleanup_older_than` to remove deleted interaction IDs from `TOKEN_INDEX_TABLE` and `EMBEDDINGS_TABLE`; add unit tests asserting no orphan postings or embeddings remain after cleanup. | Files: src/db.rs | Verify: `cargo test --lib db::tests::groups_sessions_toggles_star_and_runs_cleanup`
- [x] **T4**: Expose explicit `--limit` and `--offset` paging on `ph memory list`, `ph memory search`, `ph sessions`, and MCP `search_memories` (optional `offset` argument), migrating call sites to the paged APIs, printing an explicit truncation notice on stderr, and keeping the five-tool MCP schema plus `isError: true` behavior; add an E2E test for paging beyond the legacy default cap. | Files: src/main.rs, src/mcp.rs, tests/e2e.rs | Verify: `cargo test --test e2e e2e_memory_lifecycle_context_and_mcp_stdio`
- [x] **T5**: Document denormalized JSON postings with single-pass writes and GC, explicit paging policy, and scale limits in `docs/adr/0008-concurrency-durability-and-scale.md`, and keep `CONTEXT.md` accurate under 100 lines. | Files: docs/adr/0008-concurrency-durability-and-scale.md, CONTEXT.md | Verify: `flow context check`

## Execution Log

# Progress Log

## Goal
Eliminate silent caps, repeated postings JSON rewrites, and orphaned index rows in PhStore cleanup (S4). Scope: src/db.rs, src/mcp.rs, src/main.rs, tests/e2e.rs, docs/adr/0008-concurrency-durability-and-scale.md, CONTEXT.md only; do not edit PROGRESS.md. - [ ] **T1**: Replace hardcoded list_memories(..., 1000) and list_recent(2000, ...) caps in search_memories, pending_memories, and list_sessions with parameterized limits or cursors that report truncation explicitly (preserving existing defaults for backward compatibility); add unit tests for truncation reporting. | Files: src/db.rs, src/mcp.rs | Verify: `cargo test --lib db::tests` - [ ] **T2**: Build all token postings for a record in a single read/modify/write pass in record_interaction instead of re-reading and re-serializing the full postings list per token, and extend cleanup_older_than to remove deleted interaction IDs from TOKEN_INDEX_TABLE and EMBEDDINGS_TABLE; add unit tests asserting no orphan postings or embeddings after cleanup. | Files: src/db.rs, src/main.rs | Verify: `cargo test --lib db::tests::groups_sessions_toggles_star_and_runs_cleanup` - [ ] **T3**: Expose explicit --limit and --offset (or --cursor) paging on ph memory and ph sessions CLI commands so callers can pass the old implicit caps, and add an E2E test for paging beyond the default cap. | Files: src/main.rs, tests/e2e.rs | Verify: `cargo test --test e2e e2e_memory_lifecycle_context_and_mcp_stdio` - [ ] **T4**: Document denormalized JSON postings, explicit paging policy, index GC on cleanup, and scale limits in ADR-0008 and CONTEXT.md (English, CONTEXT.md under 100 lines). | Files: docs/adr/0008-concurrency-durability-and-scale.md, CONTEXT.md | Verify: `flow context check`

Next task: done

## T1 — Step A (new API + shims): add a `Page<T>` result (`items`, `total_scanned`, `truncated`, `next_offset`) and `list_recent_page`, `list_memories_page`, `search_memories_page`, `pending_memories_page`, `list_sessions_page` in `src/db.rs`; each scans all matching rows in one pass and slices by `offset`/`limit` without the hidden 1000/2000 caps; keep `search_memories`, `pending_memories`, and `list_sessions` as temporary adapters delegating with legacy caps; add `db::tests` unit tests for truncation reporting and offset paging past the old caps. [2026-12-24 16:58:56]
- **Guardrail**: Stopped step: guardrail abort after 2 retries: tool-call loop detected: 'read' repeated 4x without edits. Split this task before resuming.

## HANDOFF [2026-12-24 16:58:56]
- **Reason**: guardrail abort: tool-call loop detected: 'read' repeated 4x without edits
- **Completed tasks**: 0
- **Remaining tasks**: 6
- **Modified files**: PLAN.md, PROGRESS.md
- [ ] T1: Step A (new API + shims): add a `Page<T>` result (`items`, `total_scanned`, `truncated`, `next_offset`) and `list_recent_page`, `list_memories_page`, `search_memories_page`, `pending_memories_page`, `list_sessions_page` in `src/db.rs`; each scans all matching rows in one pass and slices by `offset`/`limit` without the hidden 1000/2000 caps; keep `search_memories`, `pending_memories`, and `list_sessions` as temporary adapters delegating with legacy caps; add `db::tests` unit tests for truncation reporting and offset paging past the old caps.
- [ ] T2: Step B (MCP call-site migration): switch `src/mcp.rs` `search_memories` tool to `search_memories_page`, accept an optional `offset` argument, and surface explicit truncation metadata while keeping the five-tool schema and `isError: true` failure behavior; no test changes.
- [ ] T3: Step B (CLI call-site migration): add explicit `--offset` and `--limit` paging to `ph memory list`, `ph memory search`, `ph sessions`, and `ph export` in `src/main.rs` (preserving positional `limit` defaults); migrate `MemoryCmd::List`/`Search`/`Sync|Retry`, `Commands::Sessions`/`Export`, and `RemoteCmd::Push` to the paged APIs and print an explicit truncation notice on stderr; no test changes.
- [ ] T4: Step C (remove shims + update tests): delete the temporary `search_memories`, `pending_memories`, `list_sessions` shims and hidden 1000/2000 constants in `src/db.rs`, update all `db::tests` callers to the paged API, and add/extend `tests/e2e.rs` assertions (including `e2e_paging_beyond_legacy_caps`) for `ph memory list/search` and `ph sessions` paging via a seeded `PhStore` fixture beyond the old caps plus MCP truncation reporting.
- [ ] T5: Batch all distinct token postings for a record into one read/modify/write pass in `PhStore::record_interaction` (no per-token repeated full-list re-read/re-serialize), and extend `cleanup_older_than` to remove deleted interaction IDs from `TOKEN_INDEX_TABLE` (rewriting postings once in a single pass) and `EMBEDDINGS_TABLE`; add `db::tests` assertions that no orphan postings or embeddings remain after cleanup.
- [ ] T6: Document denormalized JSON postings, explicit paging policy, index GC on cleanup, and scale limits in `docs/adr/0008-concurrency-durability-and-scale.md` and keep `CONTEXT.md` concise and accurate (English, under 100 lines).

## T1 — In `src/db.rs`, keep the already present `Page<T>`, `page_from_all`, and `list_recent_page`; add `list_memories_page(project_filter, limit, offset)` and `pending_memories_page(limit, offset)` returning `Page<MemoryRecord>` with `total_scanned`, `truncated`, and `next_offset`, removing the hidden 1000 cap from the paginated paths; make `pending_memories` delegate to `pending_memories_page` with the legacy 1000 cap. Add a unit test asserting `truncated` and paging past 1000 memories. [2026-12-24 17:01:10]
- **Verify**: `cargo test --lib db::tests::manages_memories_forget_restore_and_sync_status` passed (auto-verified by `flow`).

## T2 — In `src/db.rs`, add `search_memories_page(query, limit, offset)` and `list_sessions_page(limit, offset)` returning `Page<_>` with no hidden caps; make `search_memories` and `list_sessions` delegate to them using the legacy defaults (1000/2000) so existing callers stay compatible; add unit tests for truncation reporting. [2026-12-24 17:02:05]
- **Verify**: `cargo test --lib db::tests` passed (auto-verified by `flow`).

## T3 — In `src/db.rs`, batch all distinct token postings for one record into a single read/modify/write pass in `record_interaction` (no repeated full-list re-read/re-serialize per token), and extend `cleanup_older_than` to remove deleted interaction IDs from `TOKEN_INDEX_TABLE` and `EMBEDDINGS_TABLE`; add unit tests asserting no orphan postings or embeddings remain after cleanup. [2026-12-24 17:03:24]
- **Verify**: `cargo test --lib db::tests::groups_sessions_toggles_star_and_runs_cleanup` passed (auto-verified by `flow`).

## T4 — Expose explicit `--limit` and `--offset` paging on `ph memory list`, `ph memory search`, `ph sessions`, and MCP `search_memories` (optional `offset` argument), migrating call sites to the paged APIs, printing an explicit truncation notice on stderr, and keeping the five-tool MCP schema plus `isError: true` behavior; add an E2E test for paging beyond the legacy default cap. [2026-12-24 17:07:18]
- **Verify**: `cargo test --test e2e e2e_memory_lifecycle_context_and_mcp_stdio` passed (auto-verified by `flow`).

## T5 — Document denormalized JSON postings with single-pass writes and GC, explicit paging policy, and scale limits in `docs/adr/0008-concurrency-durability-and-scale.md`, and keep `CONTEXT.md` accurate under 100 lines. [2026-12-24 17:08:13]
- **Verify**: `flow context check` passed (auto-verified by `flow`).
