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
