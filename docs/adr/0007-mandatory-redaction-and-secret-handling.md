# ADR-0007: Mandatory store-boundary redaction and secret handling

## Status
Accepted

## Date
2026-12-24

## Context
ADR-0002 required keeping captured content free of secrets, but placed redaction
in the capture adapters (`src/hook.rs`, `src/importer.rs`, `src/mcp.rs`) while
`PhStore::record_interaction` and `PhStore::add_memory` persisted whatever they
received. Any new caller (CLI memory commands, analysis, MCP tools, or future
adapters) could therefore write credentials into `redb` or transmit them to
Sapiens without passing through an adapter. A 2026-12-24 audit recorded this
drift for memories and remote proposals. The pattern list was also limited to
`sk-`, `ghp_`, `glpat-`, `xoxb-`, and `AIza`, missing common token formats.

## Decision
Enforce redaction at the persistence boundary and at remote send time, in
addition to (not instead of) adapter-level redaction:

1. **Store boundary** (`PhStore`): add a `redact_secrets: bool` field (default
   `true` in `PhStore::open`, configured via `PhStore::open_with_config(path, &cfg)`
   using `PhConfig::redact_secrets`, with `set_redact_secrets` override).
   - `PhStore::record_interaction` redacts `prompt` and `response` **before**
     `compute_capture_hash`, token-index construction, and persistence, so raw
     and pre-redacted input yield the same `capture_hash` and no secret reaches
     `INTERACTIONS_TABLE` or `TOKEN_INDEX_TABLE`.
   - `PhStore::add_memory` redacts `content` before constructing `MemoryRecord`
     and persisting, so `sync_status` reflects the stored (redacted) text.
   - `PhConfig::redact_secrets = false` disables store redaction explicitly.
   - **Env override** (`PH_REDACT_SECRETS`, resolved by
     `config::resolve_redact_secrets`): deterministic precedence
     `PH_REDACT_SECRETS` > `PhConfig::redact_secrets`. Recognized values
     (trimmed, case-insensitive): `1`/`true`/`yes`/`on` enable, `0`/`false`/
     `no`/`off` disable; empty or unrecognized values fall back to the config
     value. The resolved value is applied by `PhStore::open_with_config` and
     by every adapter (`hook`, `import`, `wrap`, `mcp`, `memory add`,
     `analyze --save`, Sapiens payloads), so a per-process opt-out works
     without racing `~/.ph/config.json` writes.
   - **Hash identity and historical rows**: `compute_capture_hash` is computed
     over the *effective* (resolved) text, so toggling the flag changes the
     `capture_hash` identity of the same raw content — the same prompt
     captured with redaction on and off yields two distinct rows. Toggling
     never re-redacts already persisted rows; historical data requires a
     deliberate re-redaction pass.
2. **Extended patterns** (`db::redact_secrets`, replacing matches with
   `[REDACTED]`):
   - Prefix rules with minimum tail lengths and token-boundary checks:
     `sk-proj-` (16), `github_pat_` (16), `ghp_` (7), `glpat-` (7),
     `xoxp-`/`xoxb-`/`xoxr-` (7), `sk-` (7), `AIza` (16), and `AKIA` (16,
     uppercase alphanumeric body only). Longer prefixes are checked first.
   - `Bearer <token>` case-insensitively, with a token body of at least 8
     characters, preserving the `Bearer ` label.
   - PEM private-key blocks (`-----BEGIN <TYPE> PRIVATE KEY-----` through the
     matching `-----END ... PRIVATE KEY-----`, or the base64 body if no END
     marker is present).
   - Token-boundary checks and minimum lengths avoid false positives on
     ordinary words and short identifiers. Redaction is idempotent: applying
     `redact_secrets` twice produces the same string and does not corrupt
     surrounding text, so adapter-level and store-level redaction compose
     safely.
3. **Remote payload defense in depth** (`src/sapiens.rs`):
   - `propose_memory` redacts memory text before sending under
     `cfg.redact_secrets`.
   - `send_json` recursively redacts every JSON string value in outgoing bodies
     (`redact_json_values`), covering `search_memories` queries,
     `set_canonical_fact` values, and all other remote requests. HTTP auth
     (`bearer_auth`) is never modified.

## Consequences
- Positive: every capture and memory write is protected regardless of caller,
  dedup hashes are computed over redacted content, and remote payloads are
  scrubbed centrally even for callers that bypass `PhStore`.
- Positive: idempotent redaction allows defense in depth without double-redaction
  artifacts or false positives on ordinary tokens.
- Negative: pattern-based redaction cannot detect arbitrarily formatted
  credentials; maintaining prefixes and length constraints is an ongoing task.
- Neutral: users can opt out with `security_redact_secrets = false` or the
  `PH_REDACT_SECRETS` env override (env wins), which disables store and
  remote-payload redaction as well as adapter redaction; toggling changes
  `capture_hash` identity and does not re-redact persisted rows.

## Scope/Files (decision → code symbols)
- `src/db.rs` — `redact_secrets`, `SECRET_PREFIXES`, `REDACTED`, `PhStore` (`redact_secrets`, `open_with_config`, `set_redact_secrets`, `redact_secrets_enabled`), `record_interaction`, `add_memory`, `compute_capture_hash`, unit tests in `db::tests`.
- `src/config.rs` — `PhConfig::redact_secrets`, `resolve_redact_secrets` (`PH_REDACT_SECRETS` env override).
- `src/hook.rs` — `run_hook`; `src/importer.rs` — `import_tool`, `wrap_tool` (idempotent adapter-level redaction).
- `src/main.rs` — `PhStore::open_with_config` call-sites, `Commands::Memory(MemoryCmd::Add)`, `Commands::Analyze { save }`.
- `src/mcp.rs` — `handle_tool_call` (`save_memory`).
- `src/sapiens.rs` — `propose_memory`, `send_json`, `redact_json_values`.
- `tests/e2e.rs` — `e2e_memory_lifecycle_context_and_mcp_stdio`, `e2e_remote_push_analyze_and_semantic_search_with_mock_servers`.
