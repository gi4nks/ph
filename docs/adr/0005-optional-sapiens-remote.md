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
- Configuration is optional and layered: `PH_SAPIENS_URL`/`PH_SAPIENS_TOKEN`/`PH_SAPIENS_SCOPE` env vars override `SAPIENS_URL`/`SAPIENS_TOKEN`, which override `~/.ph/config.json` fields (`sapiens_enabled`, `sapiens_url`, `sapiens_token`, `sapiens_scope`, `sapiens_auto_sync`) — see `resolve_sapiens_url/token/scope` in `src/config.rs`.
- When no URL is configured, all Sapiens features degrade gracefully to local-only operation (context building skips remote sections; `ph doctor`/`ph status` report `sapiens:off`).
- Pending-sync fallback: memories are stored locally with `hub_sync_status = "pending"` and interactions carry `synced_to_sapiens`; `ph remote` pushes pending memories and starred-but-unsynced interactions (`PhStore::pending_memories`, sync status in `src/db.rs`). When `sapiens_auto_sync` is on, `save_memory` also attempts a remote push, marking status `pending` on failure so nothing is lost.

## Consequences
- Positive: zero-dependency local operation; offline-safe sync with retry via pending queue; secrets/tokens resolved from env first so credentials need not live on disk.
- Negative: remote API surface (endpoints, auth) must be maintained against an external service; sync state adds columns/flags to the local schema.
- Neutral: `ph status`/`ph doctor` surface pending counts so users can see sync backlog.

## Scope/Files
- `src/sapiens.rs` (remote client)
- `src/config.rs` (`sapiens_*` config fields, `resolve_sapiens_*`)
- `src/db.rs` (`hub_sync_status`, `synced_to_sapiens`, `pending_memories`)
- `src/context.rs` (optional remote context sections)
- `src/main.rs` (`Sapiens` and `Remote` subcommands, status/doctor reporting)