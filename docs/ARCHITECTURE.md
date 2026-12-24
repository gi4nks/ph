# Architecture

`ph` is a pure-Rust (`edition = "2021"`) single-binary CLI and MCP stdio server designed for fast startup (<5ms) and zero external runtime or C-library dependencies.

## Storage (`src/db.rs`)

Data lives in a single ACID `redb` file (`~/.ph/ph.redb`, overridable via `PH_DB` or `PH_HOME`):

| Table | Key | Value | Purpose |
|---|---|---|---|
| `meta` | `&str` | `u64` | Auto-increment counters (`next_interaction_id`, `next_memory_id`) |
| `interactions` | `u64` | JSON (`Interaction`) | Captured prompts, responses, `project`, `workdir`, `session_id`, `starred`, `synced_to_sapiens` |
| `capture_hashes` | `&str` (SHA-256) | `u64` | O(1) contextual deduplication across hooks and imports |
| `token_index` | `&str` | JSON `Vec<u64>` | Inverted index for pure-Rust BM25 full-text search |
| `embeddings` | `u64` | JSON `Vec<f32>` | Optional vector embeddings for Reciprocal Rank Fusion (`search_hybrid`) |
| `memories` | `u64` | JSON (`MemoryRecord`) | Durable project/work memories with `hub_sync_status` (`local`/`synced`/`pending`) and `forgotten` flag |

## Configuration (`src/config.rs`, `src/setup.rs`)

- Stored in `~/.ph/config.json` with `0600` file permissions on Unix.
- Supports `PH_HOME`, `PH_DB`, `PH_SAPIENS_URL`, `PH_SAPIENS_TOKEN`, and `PH_SAPIENS_SCOPE` environment overrides.
- `sapiens_enabled` (`bool`, default `false`) cleanly toggles remote Sapiens integration without erasing saved URL/scope/token settings.

## AI & Retrieval (`src/ai.rs`, `src/context.rs`)

- OpenAI-compatible HTTP client over `reqwest` (`rustls-tls`) for `/models`, `/chat/completions` (`ph analyze`), and `/embeddings` (`ph embed-all`).
- `ph context` combines verified Sapiens canonical facts (`## Canonical Facts (Sapiens Verified)`), non-sensitive local memories, optional Sapiens shared memories, and recent/relevant interactions under a unified `--budget` character ceiling.

## Optional Sapiens Remote (`src/sapiens.rs`)

- Instead of running a separate `ph` HTTP server, `ph` optionally connects to an external Sapiens instance (`/live`, `/v1/facts/canonical`, `/v1/memories/search`, `/v1/proposals`).
- Failed or offline writes fall back to `hub_sync_status = "pending"` and can be flushed via `ph memory sync` or `ph remote push`.

## MCP Stdio Server (`src/mcp.rs`)

Implements JSON-RPC 2.0 over stdin/stdout exposing:
- `search_history`
- `get_interaction`
- `get_project_context`
- `search_memories`
- `save_memory`

## ADR Decision → Code Symbol Matrix (audit 2026-12-24)

| ADR | Decision | Real code symbols | Audit / drift |
|---|---|---|---|
| 0001 | Pure-Rust single binary, redb, no C deps | `Cargo.toml`; `config::ph_home_dir`, `config::resolve_db_path`, `db::PhStore::open` (6 `TableDefinition`s), `main::Cli` | None; `PH_HOME`/`PH_DB`/`cfg.db_path` resolve path |
| 0002 | Local-first capture, SHA-256 dedup, secret redaction | `db::compute_capture_hash`, `db::redact_secrets`, `db::PhStore::record_interaction`, `config::PhConfig::redact_secrets`, `hook::run_hook`, `importer::{import_tool, wrap_tool}` | **Partial**: redaction only in the 3 interaction adapters; `add_memory`, MCP `save_memory`, `analyze --save`, `remote push` do not redact |
| 0003 | In-DB BM25 + optional embeddings + RRF | `db::{tokenize, search_interactions, search_hybrid, cosine_similarity, store_embedding, has_embedding}`, `ai::fetch_embedding`, `main::Commands::EmbedAll`, `config::PhConfig::embed_model` | **Resolved**: command is `ph embed-all`, not `embed`; `search_memories` is token hit-count, not BM25; `build_project_context` filters sensitive/personal memories |
| 0004 | MCP stdio with 5 JSON-RPC tools | `mcp::{run_mcp_stdio, handle_tool_call}`, `context::{build_project_context, ContextBundle}`, `db::{search_interactions, get_interaction, search_memories, add_memory}` | Boundaries: `search_history` BM25-only; `get_project_context` returns `formatted` text; `save_memory` hardcodes sensitivity `"normal"` and skips redaction |
| 0005 | Optional Sapiens remote + pending-sync fallback | `sapiens::{health_check, search_memories, propose_memory, get_canonical_facts, set_canonical_fact, delete_canonical_fact}`, `config::{resolve_sapiens_url, resolve_sapiens_token, resolve_sapiens_scope}`, `db::{pending_memories, unsynced_starred_interactions, set_memory_sync_status, mark_interaction_synced}` | **Resolved**: `resolve_sapiens_scope` = `PH_SAPIENS_SCOPE` > `cfg.sapiens_scope` > `"personal"` (no `SAPIENS_SCOPE`); `resolve_sapiens_url` requires `sapiens_enabled`; `ph version` shows `sapiens:off` |
| 0006 | Hook, import, wrap capture adapters | `hook::{run_hook, project_name_from_cwd}`, `importer::{import_tool, wrap_tool, parse_jsonl_turns, default_tool_paths, ImportStats}`, `setup::{run_setup, print_hook_setup}`, `main::Commands::External` | None; `default_tool_paths` is private, adapters gate redaction on `cfg.redact_secrets` |

Shared invariants confirmed: all capture paths use `PhStore::record_interaction`; all recall uses `PhStore::{search_interactions, search_memories, search_hybrid}` and `context::build_project_context`; Sapiens config resolves through `config::resolve_sapiens_*`.
