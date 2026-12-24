# ADR-0004: MCP stdio server exposing five JSON-RPC tools

## Status
Accepted

## Date
2025-01-01

## Context
AI coding agents need programmatic access to `ph`'s captured history and
memories. Rather than building a custom plugin API or an HTTP service, `ph`
adopts the Model Context Protocol (MCP) so any MCP-compatible client can use
the same tools over a standard transport.

## Decision
- Expose an MCP server over stdio (`run_mcp_stdio` in `src/mcp.rs`): one JSON-RPC 2.0 request per stdin line, one response per stdout line, protocol version `2024-11-05`.
- Implement `initialize`, `tools/list`, and `tools/call`; notifications are ignored and unknown methods return JSON-RPC error `-32601`, parse failures return `-32700`.
- Expose exactly five tools (all dispatched by `handle_tool_call`):
  1. `search_history` — `PhStore::search_interactions(query, project, tool, limit)`; BM25 text only (no semantic/RRF), default `limit = 10`.
  2. `get_interaction` — `PhStore::get_interaction(id)`; requires integer `id`, returns `isError: true` if absent.
  3. `get_project_context` — `build_project_context(store, cfg, project, query, budget)`; defaults `project` to cwd-derived `default_project` and `budget = 4000`; returns `ContextBundle.formatted` text (includes optional Sapiens canonical facts/shared memories; filters sensitive/personal local memories).
  4. `search_memories` — `PhStore::search_memories(query, project, limit)`; token-overlap ranking over non-forgotten memories, default `limit = 10`.
  5. `save_memory` — `PhStore::add_memory(project, scope, kind, "normal", content, None, sync_status)`; defaults `kind = "note"`, `scope = "project"`; when `cfg.sapiens_auto_sync && resolve_sapiens_url(cfg).is_some()`, calls `sapiens::propose_memory` and sets `sync_status` to `"synced"`/`"pending"`, otherwise `"local"`.
- Tool results are returned as MCP text content blocks; tool failures are returned as `isError: true` results rather than protocol errors.

## Consequences
- Positive: standard protocol means zero client-side integration work for MCP-compatible agents; stdio keeps deployment to a single local process with no ports or auth.
- Negative: stdio supports a single client per process; tool schemas must be kept in sync with `PhStore` signatures manually.
- Neutral: Sapiens sync remains optional — tools degrade to local-only operation when no Sapiens URL is configured.

## Scope/Files (decision → code symbols)
- `src/mcp.rs` — `run_mcp_stdio`, `handle_tool_call`, `tools/list` schemas (verbatim five tools).
- `src/context.rs` — `build_project_context`, `ContextBundle.formatted`.
- `src/db.rs` — `search_interactions`, `get_interaction`, `search_memories`, `add_memory`.
- `src/sapiens.rs` — `propose_memory`; `src/config.rs` — `resolve_sapiens_url`, `PhConfig::sapiens_auto_sync`.
- `src/main.rs` — `Commands::Mcp` dispatch.

## Audit (2026-12-24) — MCP tool boundaries
- `save_memory` has **no `sensitivity` argument** (hardcoded `"normal"`) and does **not** apply `redact_secrets`, unlike `ph memory add` which accepts `--sensitivity` and skips auto-sync for `"sensitive"`.
- `search_history` is strictly BM25; hybrid search is only reachable via `ph search --semantic`.
- `get_project_context` returns plain formatted text, not the serialized JSON `ContextBundle` returned by `ph context --json`.