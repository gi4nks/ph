# ADR-0005: Optional external Sapiens remote with pending-sync fallback

## Status
Accepted

## Date
2025-01-01

## Context
`ph` is local-first (ADR-0002), but teams may want to share curated memories
and canonical facts across machines. Rather than requiring a server, the
remote "Sapiens" memory service is strictly optional: the tool must remain
fully functional offline, and sync failures must never lose data.

## Decision
- Sapiens integration lives in `src/sapiens.rs` (async, `reqwest` with a 10s timeout): `health_check`, `search_memories`, `propose_memory`, `get_canonical_facts`, `set_canonical_fact`, `delete_canonical_fact`.
- Configuration is optional and layered via `resolve_sapiens_url` / `resolve_sapiens_token` / `resolve_sapiens_scope` in `src/config.rs`:
  - `resolve_sapiens_url`: returns `None` unless `cfg.sapiens_enabled` is `true`; then `PH_SAPIENS_URL` > `SAPIENS_URL` > `cfg.sapiens_url` (trailing `/` trimmed).
  - `resolve_sapiens_token`: `PH_SAPIENS_TOKEN` > `SAPIENS_TOKEN` > `cfg.sapiens_token`; not gated by `sapiens_enabled`.
  - `resolve_sapiens_scope`: `PH_SAPIENS_SCOPE` > `cfg.sapiens_scope` > `"personal"`; **no `SAPIENS_SCOPE` fallback** and not gated by `sapiens_enabled`.
- When no URL is resolved, all Sapiens features degrade gracefully to local-only operation (`build_project_context` skips remote sections; `print_version` shows `sapiens:off` when disabled / `sapiens:on(no-url)` when enabled without URL, and `ph doctor` prints `sapiens: unconfigured (optional)`).
- Pending-sync fallback: memories are stored locally with `hub_sync_status` (`"local"`/`"synced"`/`"pending"`) and interactions carry `synced_to_sapiens`; `ph remote push` pushes `pending_memories` and starred-but-unsynced interactions (`unsynced_starred_interactions`), while `ph memory sync`/`retry` flushes pending memories only. When `sapiens_auto_sync` is on and a URL is resolved, `save_memory` (MCP), `ph memory add`, and `ph analyze --save` attempt `sapiens::propose_memory`, marking status `"pending"` on failure so nothing is lost.

## Consequences
- Positive: zero-dependency local operation; offline-safe sync with retry via pending queue; secrets/tokens resolved from env first so credentials need not live on disk.
- Negative: remote API surface (endpoints, auth) must be maintained against an external service; sync state adds columns/flags to the local schema.
- Neutral: `ph status`/`ph doctor` surface pending counts so users can see sync backlog.

## Scope/Files (decision → code symbols)
- `src/sapiens.rs` — `client()` (10s timeout), `send_json` (bearer auth), `health_check` (`/live`), `search_memories` (`/v1/memories/search`), `propose_memory` (`/v1/proposals`), `get_canonical_facts` / `set_canonical_fact` / `delete_canonical_fact` (`/v1/facts/canonical`), `CanonicalFactSummary`.
- `src/config.rs` — `PhConfig::sapiens_enabled/sapiens_url/sapiens_token/sapiens_scope/sapiens_auto_sync`, `resolve_sapiens_url/token/scope`, `print_version`.
- `src/db.rs` — `MemoryRecord::hub_sync_status`, `Interaction::synced_to_sapiens`, `pending_memories`, `set_memory_sync_status`, `unsynced_starred_interactions`, `mark_interaction_synced`, `DbStats::pending_sync`, `stats`.
- `src/context.rs` — `build_project_context` (optional canonical facts and shared memories).
- `src/main.rs` — `Commands::Sapiens` / `Commands::Remote` / `Commands::Status` / `Commands::Doctor`, `MemoryCmd::Sync|Retry`, `Commands::Analyze { save }`.

## Audit (2026-12-24) — env-layering and reporting drift resolved
- Previous draft implied `SAPIENS_SCOPE` env fallback for `resolve_sapiens_scope`; the code only reads `PH_SAPIENS_SCOPE`, then `cfg.sapiens_scope`, then `"personal"`.
- Previous draft attributed `sapiens:off` to `ph doctor`/`ph status`; in code `print_version` (`ph version`) emits `sapiens:off`, `ph doctor` emits `sapiens: unconfigured (optional)`, and `ph status` shows `pending_sapiens_sync` from `DbStats`.
- `resolve_sapiens_url` additionally gates on `sapiens_enabled`, so env vars alone cannot enable Sapiens.