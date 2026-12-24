# ADR-0008: Concurrency, durability, and scale

## Status
Accepted

## Date
2026-12-24

## Context
`ph` runs as short-lived processes launched concurrently from AI CLI hooks,
import/wrap commands, the MCP stdio server, and interactive CLI invocations.
`redb` permits a single writer per database file at a time; a burst of hook
invocations (or a long-running `ph mcp` process holding the store) can therefore
make `Database::create` fail with `DatabaseAlreadyOpen` even though no data is
corrupt. A 2026-12-24 audit also found that hook capture silently discarded
stderr, that real error strings were replaced with `"pending"` when Sapiens sync
failed, and that dropped captures and sync failures left no durable trace beyond
a one-line message. Without observable counters and `PH_DEBUG` diagnostics,
silent capture loss is indistinguishable from deduplicated or empty turns.

## Decision
Keep the embedded single-writer `redb` store (ADR-0001) and make contention and
failure handling explicit rather than silent:

1. **Single-writer concurrency with bounded backoff** (`src/db.rs`):
   - `PhStore::open_with_redaction` (used by `open` and `open_with_config`)
      initializes all tables in one write transaction and retries
     `Database::create` only on lock contention (`DatabaseAlreadyOpen` /
     `"already open"`), using exponential backoff with jitter (10 ms base,
     250 ms cap) within a 5-second `OPEN_RETRY_BUDGET`.
   - Non-contention errors fail fast with the underlying error detail; exhausted
     retries report attempt count, elapsed time, and the last error.
   - Calls are short and transactional: capture, memory writes, and counter
     increments each commit a single write transaction, minimizing the window
     in which the file lock is held. A 5-second budget bounds worst-case hook
     latency instead of blocking indefinitely.
2. **Hook capture durability and diagnostics** (`hooks/*`, `src/main.rs`):
   - Detached fire-and-forget capture remains the default so the host CLI is
     never blocked; stdout protocol output is preserved and child stderr is
     captured to a temp file rather than blindly discarded.
   - With `PH_DEBUG` enabled, execution is synchronous (or propagates the child
     exit code in detached POSIX hooks), stderr diagnostics are emitted, and
     non-zero `ph` exits propagate instead of being swallowed.
   - On capture failure, `hook_failure` increments `dropped_captures`, prints
     the stage/tool/error summary, and exits non-zero.
3. **Sapiens sync retries and error preservation** (`src/sapiens.rs`, `src/main.rs`):
   - `send_with_retry` performs up to 3 attempts with exponential backoff
     (50 ms base) on HTTP 5xx and request timeouts (10 s client timeout),
     preserving the HTTP status and response body in the final error; 4xx and
     non-timeout transport errors fail immediately.
   - Sync failures retain the real error string when transitioning memories to
     `pending` (no `Err(_) => "pending"`), and call `record_sync_failure` with
     `PH_DEBUG` stderr diagnostics so the cause is recoverable.
4. **Observability counters** (`src/db.rs`, `src/main.rs`):
   - `META_TABLE` (`u64` key/value) persists monotonic `dropped_captures` and
     `sync_failures` counters via `record_dropped_capture` /
     `record_sync_failure` (`increment_meta_counter`), read via `DbStats::stats`
     with missing keys defaulting to 0.
   - `ph status` displays both counters and emits a `PH_DEBUG` line when either
     is non-zero; `PH_DEBUG` diagnostics are gated by `ph_debug_enabled`
     (false for unset, `0`, `false`, `no`).

5. **Denormalized JSON postings, single-pass writes, and index GC** (`src/db.rs`):
   - `TOKEN_INDEX_TABLE` maps a token to a JSON array of interaction IDs. To
     avoid O(tokens²) full-list re-reads and re-serializations on ingest,
     `record_interaction` computes the distinct tokens for the redacted record
     and applies all postings in one read/modify/write pass per token (batched
     before committing the write transaction).
   - `cleanup_older_than` performs index garbage collection in the same pass as
     deletion: it removes deleted interaction IDs from `TOKEN_INDEX_TABLE`
     (rewriting each affected posting list once) and from `EMBEDDINGS_TABLE`,
     so no orphan postings or embeddings remain.
6. **Explicit paging policy** (`src/db.rs`, `src/mcp.rs`, `src/main.rs`):
   - Hidden 1000/2000 result caps are removed from paginated paths. Paged
     queries (`list_recent_page`, `list_memories_page`, `search_memories_page`,
     `pending_memories_page`, `list_sessions_page`) scan all matching rows once
     and slice by explicit `offset`/`limit`, returning `Page<T>` with `items`,
     `total_scanned`, `truncated`, and `next_offset`.
   - CLI commands (`ph memory list`, `ph memory search`, `ph sessions`,
     `ph export`) accept `--limit`/`--offset`; MCP `search_memories` accepts an
     optional `offset` and reports truncation metadata. When `truncated` is
     true, callers emit an explicit stderr notice so partial results are never
     mistaken for exhaustive ones.

## Consequences
- Positive: concurrent hook bursts wait briefly instead of failing immediately,
  and lock contention is bounded so the host CLI cannot hang.
- Positive: capture loss, sync failures, and their root causes are durable and
  inspectable via `ph status` and `PH_DEBUG`, preserving ADR-0002/ADR-0005
  local-first durability without dropping data.
- Positive: batched postings and cleanup GC keep the inverted index consistent
  and avoid repeated full posting-list rewrites; explicit paging removes
  silent truncation of large histories without breaking legacy callers.
- Negative: the 5-second open budget and 3-attempt remote retry add bounded
  latency on persistent contention or repeated 5xx responses; detached hooks
  still cannot guarantee delivery if the process is killed before commit.
- Negative: paged queries scan all matching rows in one pass, so cost grows
  with total corpus size even for small pages; postings are stored as denormalized
  JSON arrays and rewritten as a whole, which favors local-first scale (thousands
  to low hundreds of thousands of interactions) over very large deployments.
- Neutral: single-writer `redb` remains the scalability ceiling for very high
  write concurrency; horizontal scaling would require a different storage
  architecture and is out of scope for this local-first tool.

## Scale limits
- Storage/ingest: bounded by `redb` single-writer throughput and the 5-second
  open retry budget; one batched posting write per distinct token per record.
- Search/paging: one full scan of matching rows per paged query; explicit
  `limit`/`offset` and `truncated`/`next_offset` make result bounds visible.
- Remote: 10 s HTTP timeout, up to 3 retries on 5xx/timeouts; sync failures
  remain durable as pending records with counters in `META_TABLE`.

## Scope/Files (decision → code symbols)
- `src/db.rs` — `OPEN_RETRY_BUDGET`, `OPEN_RETRY_BASE_MS`, `OPEN_RETRY_MAX_MS`,
  `is_open_lock_contention`, `open_backoff`, `PhStore::open_with_redaction`,
  `META_TABLE`, `COUNTER_DROPPED_CAPTURES`, `COUNTER_SYNC_FAILURES`,
  `increment_meta_counter`, `record_dropped_capture`, `record_sync_failure`,
  `DbStats`, `PhStore::stats`, `Page<T>`, `page_from_all`, `list_recent_page`,
  `list_memories_page`, `search_memories_page`, `pending_memories_page`,
  `list_sessions_page`, `record_interaction` token batching, `cleanup_older_than`
  index GC; unit tests in `db::tests`.
- `src/main.rs` — `ph_debug_enabled`, `debug_diag`, `record_sync_failure`,
  `hook_failure`, `Commands::Status` counter output, pending-sync error handling,
  `--limit`/`--offset` paging and truncation notices.
- `src/mcp.rs` — `search_memories` `offset` argument and truncation metadata;
  five-tool schema and `isError: true` failure behavior unchanged.
- `src/sapiens.rs` — `SAPIENS_RETRY_ATTEMPTS`, `SAPIENS_RETRY_BASE_MS`,
  `client`, `send_with_retry`, `send_json`, `health_check`; unit tests in `sapiens::tests`.
- `hooks/claude/ph-hook.sh`, `hooks/codex/ph-hook.sh`, `hooks/gemini/ph-hook.sh`,
  `hooks/agy/ph-hook.sh`, `hooks/opencode/ph-plugin.ts` — `PH_DEBUG`-gated
  diagnostics and exit-code propagation with detached capture by default.
