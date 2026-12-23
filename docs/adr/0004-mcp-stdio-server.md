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
- Expose exactly five tools:
  1. `search_history` — BM25 search over captured interactions (query, optional project/tool/limit).
  2. `get_interaction` — fetch a single interaction by ID.
  3. `get_project_context` — combined local memories, Sapiens shared memories, and recent interactions via `build_project_context` with a character budget.
  4. `search_memories` — search durable project/work memories.
  5. `save_memory` — persist a memory locally and optionally sync to Sapiens when `sapiens_auto_sync` is enabled.
- Tool results are returned as MCP text content blocks; tool failures are returned as `isError: true` results rather than protocol errors.

## Consequences
- Positive: standard protocol means zero client-side integration work for MCP-compatible agents; stdio keeps deployment to a single local process with no ports or auth.
- Negative: stdio supports a single client per process; tool schemas must be kept in sync with `PhStore` signatures manually.
- Neutral: Sapiens sync remains optional — tools degrade to local-only operation when no Sapiens URL is configured.

## Scope/Files
- `src/mcp.rs` (`run_mcp_stdio`, `handle_tool_call`, tool schemas)
- `src/context.rs` (`build_project_context` used by `get_project_context`)
- `src/main.rs` (MCP subcommand dispatch)