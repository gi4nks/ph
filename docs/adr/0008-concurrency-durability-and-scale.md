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

## Consequences
- Positive: concurrent hook bursts wait briefly instead of failing immediately,
  and lock contention is bounded so the host CLI cannot hang.
- Positive: capture loss, sync failures, and their root causes are durable and
  inspectable via `ph status` and `PH_DEBUG`, preserving ADR-0002/ADR-0005
  local-first durability without dropping data.
- Negative: the 5-second open budget and 3-attempt remote retry add bounded
  latency on persistent contention or repeated 5xx responses; detached hooks
  still cannot guarantee delivery if the process is killed before commit.
- Neutral: single-writer `redb` remains the scalability ceiling for very high
  write concurrency; horizontal scaling would require a different storage
  architecture and is out of scope for this local-first tool.

## Scope/Files (decision → code symbols)
- `src/db.rs` — `OPEN_RETRY_BUDGET`, `OPEN_RETRY_BASE_MS`, `OPEN_RETRY_MAX_MS`,
  `is_open_lock_contention`, `open_backoff`, `PhStore::open_with_redaction`,
  `META_TABLE`, `COUNTER_DROPPED_CAPTURES`, `COUNTER_SYNC_FAILURES`,
  `increment_meta_counter`, `record_dropped_capture`, `record_sync_failure`,
  `DbStats`, `PhStore::stats`; unit tests in `db::tests`.
- `src/main.rs` — `ph_debug_enabled`, `debug_diag`, `record_sync_failure`,
  `hook_failure`, `Commands::Status` counter output, pending-sync error handling.
- `src/sapiens.rs` — `SAPIENS_RETRY_ATTEMPTS`, `SAPIENS_RETRY_BASE_MS`,
  `client`, `send_with_retry`, `send_json`, `health_check`; unit tests in `sapiens::tests`.
- `hooks/claude/ph-hook.sh`, `hooks/codex/ph-hook.sh`, `hooks/gemini/ph-hook.sh`,
  `hooks/agy/ph-hook.sh`, `hooks/opencode/ph-plugin.ts` — `PH_DEBUG`-gated
  diagnostics and exit-code propagation with detached capture by default.
