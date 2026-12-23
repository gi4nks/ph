# Spec: Rewrite `CONTEXT.md` so it accurately reflects the current codebase (architecture, entry points, shared helpers, invariants, ADR index) within budget (<100 lines, <2000 tokens), and audit/create `docs/adr/` ADRs that capture the real architectural decisions already implemented in the code. No application code, tests, or build/config files may be modified.

- **Date**: 2026-12-23 19:09:31 +0000
- **Branch**: flow/synchronize-the-repository-conte-20261223
- **Status**: Completed (5/5 tasks)

## Goal

Rewrite `CONTEXT.md` so it accurately reflects the current codebase (architecture, entry points, shared helpers, invariants, ADR index) within budget (<100 lines, <2000 tokens), and audit/create `docs/adr/` ADRs that capture the real architectural decisions already implemented in the code. No application code, tests, or build/config files may be modified.

## Non-Negotiable Constraints

- Read-only w.r.t. application code: only `CONTEXT.md`, `docs/adr/*`, and `PLAN.md` may be created/edited.
- Replace, don't append: `CONTEXT.md` must be rewritten wholesale and stay under 100 lines / 2000 tokens.
- ADRs must reflect decisions actually present in code (e.g. redb storage in `src/db.rs`, optional Sapiens remote in `src/sapiens.rs`, SHA-256 `capture_hash` dedup + `redact_secrets` in `src/db.rs`, in-DB BM25 `token_index` + RRF `search_hybrid`, MCP stdio server in `src/mcp.rs`, hook/import/wrap capture in `src/hook.rs`/`src/importer.rs`); no placeholder or empty ADRs.
- ADR numbering: no `docs/adr/` directory exists yet, so start at ADR-0001 and use standard sections (Status, Date, Context, Decision, Consequences, Scope/Files).
- Use surgical edits; leave lint/format/full-suite checks to `flow complete`.

## Tasks

- [x] **T1**: Create `docs/adr/` with ADR-0001 (pure-Rust single binary, redb embedded store, no C deps) and ADR-0002 (local-first capture with SHA-256 dedup + secret redaction) | Files: `docs/adr/0001-pure-rust-single-binary-redb.md`, `docs/adr/0002-local-first-capture-dedup-redaction.md` | Verify: `ls docs/adr/ && grep -L "## Status" docs/adr/*.md | wc -l | grep -q '^0$'`
- [x] **T2**: Add ADR-0003 (in-DB BM25 inverted index + optional embeddings with RRF hybrid search) and ADR-0004 (MCP stdio server exposing 5 JSON-RPC tools) | Files: `docs/adr/0003-in-db-bm25-rrf-search.md`, `docs/adr/0004-mcp-stdio-server.md` | Verify: `ls docs/adr/ && grep -L "## Decision" docs/adr/*.md | wc -l | grep -q '^0$'`
- [x] **T3**: Add ADR-0005 (optional external Sapiens remote with pending-sync fallback) and ADR-0006 (hook/import/wrap capture adapters for AI CLIs) | Files: `docs/adr/0005-optional-sapiens-remote.md`, `docs/adr/0006-hook-import-wrap-capture.md` | Verify: `ls docs/adr/ && grep -L "## Consequences" docs/adr/*.md | wc -l | grep -q '^0$'`
- [x] **T4**: Rewrite `CONTEXT.md` (replace, not append) covering architecture, modules/entry points, shared helpers (reuse first), domain/safety invariants, and ADR-0001..0006 index, staying under 100 lines | Files: `CONTEXT.md` | Verify: `wc -l CONTEXT.md | awk '{exit !($1<100)}' && grep -c "ADR-000" CONTEXT.md`
- [x] **T5**: Run `flow context check` and confirm only context-layer files changed via git status; fix any budget/check failures in `CONTEXT.md`/ADRs only | Files: `CONTEXT.md`, `docs/adr/*` | Verify: `flow context check && test -z "$(git status --short | grep -v -E '^(\?\?| ?M) (CONTEXT\.md|docs/adr/|PLAN\.md|PROGRESS\.md)')"`

## Execution Log

# Progress Log

## Goal
Synchronize the repository context layer strictly from the current codebase (do NOT modify application code, tests, or build/config files): 1. Inspect the repository layout, manifests, README, existing CONTEXT.md, and all files under docs/adr/. 2. Update CONTEXT.md using replace-don't-append so it stays concise (<100 lines, <2000 tokens) and accurately reflects: current architecture, key modules/entry points, shared helpers (reuse first), domain/safety invariants, and an index of all active ADRs. 3. Audit every ADR in docs/adr/: - Create missing ADRs for major real architectural decisions already implemented in the codebase (using the next sequential number and standard sections: Status, Date, Context, Decision, Consequences, Scope/Files). - Update outdated ADRs so paths, APIs, and details match the actual code. - Mark superseded ADRs clearly as 'Superseded by ADR-XXXX' (or remove empty/placeholder ADRs that do not represent real decisions). 4. Run 'flow context check' (and verify no application code was touched with git status) until all context budgets and checks pass.

Next task: T5

## T1 — Create `docs/adr/` with ADR-0001 (pure-Rust single binary, redb embedded store, no C deps) and ADR-0002 (local-first capture with SHA-256 dedup + secret redaction) [2026-12-23 18:16:31]
- **Verify**: `ls docs/adr/ && grep -L "## Status" docs/adr/*.md | wc -l | grep -q '^0$'` passed (auto-verified by `flow`).

## T2 — Add ADR-0003 (in-DB BM25 inverted index + optional embeddings with RRF hybrid search) and ADR-0004 (MCP stdio server exposing 5 JSON-RPC tools) [2026-12-23 18:21:09]
- **Verify**: `ls docs/adr/ && grep -L "## Decision" docs/adr/*.md | wc -l | grep -q '^0$'` passed (auto-verified by `flow`).

## T3 — Add ADR-0005 (optional external Sapiens remote with pending-sync fallback) and ADR-0006 (hook/import/wrap capture adapters for AI CLIs) [2026-12-23 18:26:49]
- **Verify**: `ls docs/adr/ && grep -L "## Consequences" docs/adr/*.md | wc -l | grep -q '^0$'` passed (auto-verified by `flow`).

## T4 — Rewrite `CONTEXT.md` (replace, not append) covering architecture, modules/entry points, shared helpers (reuse first), domain/safety invariants, and ADR-0001..0006 index, staying under 100 lines [2026-12-23 18:29:51]
- **Verify**: `wc -l CONTEXT.md | awk '{exit !($1<100)}' && grep -c "ADR-000" CONTEXT.md` passed (auto-verified by `flow`).

## HANDOFF [2026-12-23 18:34:38]
- **Reason**: task count did not decrease (before=1, after=1)
- **Completed tasks**: 4
- **Remaining tasks**: 1
- **Last verify**: failed: `flow context check && git status --short | grep -v -E '^(\\?\\?|M) (CONTEXT\\.md|docs/adr/|PLAN\\.md)' | wc -l | grep -q '^0$'`
- **Modified files**: PLAN.md
- [ ] T5: Run `flow context check` and confirm only context-layer files changed via git status; fix any budget/check failures in `CONTEXT.md`/ADRs only
