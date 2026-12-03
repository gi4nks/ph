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
