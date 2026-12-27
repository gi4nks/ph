# Repository Context

> Keep this file short (under 100 lines). Link detailed rules from `.flow.toml` `[context.rules]`.

## Architecture
- `ph` is a pure-Rust, local-first CLI + MCP stdio server for capturing AI coding interactions, searching them (BM25 + optional hybrid embeddings), and recalling durable project memory with an optional Sapiens remote sync.
- Single binary, no C dependencies: persistence is an embedded `redb` store at `~/.ph/ph.redb`; networking uses `reqwest` with `rustls` (no OpenSSL).
- All capture paths (hook, import, wrap) funnel into `PhStore::record_interaction` with SHA-256 dedup; redaction is config-gated and in-process, not end-to-end in hook shims (ADR-0006, ADR-0007). `ph setup <target>` installs bundled hooks into host CLI configs (idempotent, `--dry-run`/`--force`); OpenCode's shim calls `ph hook opencode`.
- Search lives in the same database: a denormalized JSON inverted token index with hand-rolled BM25 (batched single-pass posting writes on ingest, GC of postings and embeddings on cleanup), optional per-interaction embeddings, and Reciprocal Rank Fusion for hybrid results.
- Paging is explicit: no hidden caps on paginated paths; `Page<T>` reports `total_scanned`, `truncated`, and `next_offset`, with `--limit`/`--offset` in CLI and `offset` in MCP, plus an explicit truncation notice. Scale is bounded by `redb` single-writer throughput and full-row scans per paged query (local-first, thousands to low hundreds of thousands of interactions).
- Sapiens remote is strictly optional; failures degrade to local-only operation with a pending-sync queue so nothing is lost.

## Key Modules / Entry Points
- `src/main.rs` — CLI entry point; subcommands (`version`, `setup`, `hook`, `import`, `wrap`, `search`, `show`, `last`, `star`, `cleanup`, `context`, `memory`, `sapiens`, `config`/`settings`, `status`, `doctor`, `mcp`, `models`, `analyze`, `embed-all`, `sessions`, `timeline`, `export`, `vacuum`, `remote`) plus an `external_subcommand` fallback for `ph <tool> ...`.
- `src/db.rs` — `PhStore`: redb schema, `record_interaction`, token index + cleanup GC, `search_interactions`/`search_memories`/`search_hybrid`, `Page<T>` paged queries (`*_page`), embeddings, pending-sync state.
- `src/hook.rs` — hook capture adapter (`run_hook`, `project_name_from_cwd`); reads JSON from stdin (incl. OpenCode plugin payload) or `--prompt`/`--response`/`--cwd` flags.
- `src/importer.rs` — import/wrap adapters (`import_tool`, `wrap_tool`, `parse_jsonl_turns`, `default_tool_paths`, `ImportStats`).
- `src/mcp.rs` — MCP stdio server (`run_mcp_stdio`); JSON-RPC 2.0 with 5 tools: `search_history`, `get_interaction`, `get_project_context`, `search_memories`, `save_memory`.
- `src/context.rs` — `build_project_context`: assembles local memories, Sapiens memories, and recent interactions under a character budget.
- `src/sapiens.rs` — optional remote client (health, memory search/propose, canonical facts); `src/ai.rs` — LLM calls incl. `fetch_embedding`; `src/config.rs` — config/env resolution; `src/setup.rs` — hook installer (`install_hooks`, idempotent merge) and `print_hook_setup` guidance.

## Shared Helpers (Reuse First)
- `PhStore::record_interaction` — the only capture path (SHA-256 context dedup over in-process redacted text when `cfg.redact_secrets` is on); `PhStore` (`open_with_config`) applies idempotent `redact_secrets` to interactions and `add_memory`; adapters and `sapiens::propose_memory`/`send_json` redact as defense in depth, but hook scripts/TS shims pass raw payloads (ADR-0006, ADR-0007).
- `search_hybrid` / `search_interactions` / `search_memories` — reuse for any recall feature; do not re-implement ranking. For paged callers use `Page<T>` APIs (`list_recent_page`, `list_memories_page`, `search_memories_page`, `pending_memories_page`, `list_sessions_page`) and surface `truncated` explicitly.
- `build_project_context` — reuse for context assembly (CLI `ph context` and MCP `get_project_context`).
- `resolve_sapiens_url/token/scope` (config) — single source of truth: url requires `sapiens_enabled`, then `PH_SAPIENS_URL` > `SAPIENS_URL` > config; token `PH_SAPIENS_TOKEN` > `SAPIENS_TOKEN` > config; scope `PH_SAPIENS_SCOPE` > config > `"personal"`.
- `resolve_redact_secrets` (config) — redaction toggle precedence: `PH_REDACT_SECRETS` (`1/true/yes/on` vs `0/false/no/off`; unrecognized falls back) > `PhConfig::redact_secrets`; applied by `PhStore::open_with_config` and all adapters. Toggling changes `compute_capture_hash` identity; persisted rows are never re-redacted.
- `parse_jsonl_turns` / `default_tool_paths` — reuse for any new transcript importer.

## Domain Invariants
1. Pure Rust only: no C-linked crates, no external database servers; ship one self-contained binary (ADR-0001).
2. Local-first: all core capture/recall works offline; network access is optional and never blocks capture (ADR-0002).
3. Dedup by SHA-256 `capture_hash`; identical content is stored exactly once (ADR-0002).
4. Config-gated (`PhConfig::redact_secrets`, default on; `PH_REDACT_SECRETS` env override wins, resolved by `config::resolve_redact_secrets`) in-process redaction at the `PhStore` boundary (`record_interaction` before `compute_capture_hash`, `add_memory` before persistence) plus recursive redaction of outgoing Sapiens JSON bodies; hook shims forward raw payloads and pattern-based redaction is best-effort, not end-to-end (ADR-0006, ADR-0007). Toggling the flag changes `compute_capture_hash` identity and never re-redacts already persisted rows.
5. Sapiens sync failures mark records `pending` (`hub_sync_status` / `synced_to_sapiens`) — never drop data (ADR-0005).
6. MCP exposes exactly five tools (BM25-only `search_history`, formatted-text `get_project_context`, `save_memory` with hardcoded `"normal"` sensitivity); tool failures return `isError: true`, not protocol errors (ADR-0004).
7. Credentials resolve env-first (`PH_API_KEY` > `OPENAI_API_KEY` > config; `PH_SAPIENS_URL`/`TOKEN`/`SCOPE`), are never serialized to `config.json` (legacy values load with a warning), and Sapiens URL components are percent-encoded (ADR-0005, ADR-0010).

## ADR Index (docs/adr/)
- [ADR-0001](docs/adr/0001-pure-rust-single-binary-redb.md) — Pure-Rust single binary with embedded redb store, no C dependencies (Accepted).
- [ADR-0002](docs/adr/0002-local-first-capture-dedup-redaction.md) — Local-first capture with SHA-256 dedup and secret redaction (Accepted).
- [ADR-0003](docs/adr/0003-in-db-bm25-rrf-search.md) — In-DB BM25 inverted index with optional embeddings and RRF hybrid search (Accepted).
- [ADR-0004](docs/adr/0004-mcp-stdio-server.md) — MCP stdio server exposing five JSON-RPC tools (Accepted).
- [ADR-0005](docs/adr/0005-optional-sapiens-remote.md) — Optional external Sapiens remote with pending-sync fallback (Accepted).
- [ADR-0006](docs/adr/0006-hook-import-wrap-capture.md) — Hook/import/wrap capture, `ph setup` hook installation, and OpenCode plugin capture (Accepted).
- [ADR-0007](docs/adr/0007-mandatory-redaction-and-secret-handling.md) — Mandatory store-boundary redaction, extended secret patterns, idempotency, remote payload defense in depth (Accepted).
- [ADR-0008](docs/adr/0008-concurrency-durability-and-scale.md) — redb single-writer backoff, hook capture durability, Sapiens retries, observability counters, batched JSON postings + index GC, explicit paging and scale limits (Accepted).
- [ADR-0010](docs/adr/0010-credential-precedence-and-url-safety.md) — Env-first credentials, no secrets on disk, legacy config tolerance, Sapiens URL percent-encoding (Accepted).

<!-- Local dev environment only — remove or comment out for repositories outside this environment -->
- To publish an HTML report to PicoT, write `.tmp-report-<topic>.html` in the repo root and run `picot-upload .tmp-report-<topic>.html <topic>` (verifies SHA-256 and deletes the local file).