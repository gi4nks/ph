# ADR-0010: Env-first credential precedence and URL percent-encoding

## Status
Accepted

## Date
2026-12-24

## Context
ADR-0005 introduced Sapiens credentials (`sapiens_url`, `sapiens_scope`,
`sapiens_token`) and adopted env-first overrides for them, but LLM API keys were
still resolved config-first (`cfg.api_key` before `OPENAI_API_KEY`/`PH_API_KEY`).
`PhConfig::api_key` and `PhConfig::sapiens_token` were serialized into
`~/.ph/config.json` on every `save_config_to` call, so credentials persisted on
disk even though the file had mode `0600`. This conflicts with the local-first,
secret-minimizing posture of ADR-0007 and makes env-based credential injection
(project-local shells, CI, secret managers) unreliable when a stale on-disk key
exists.

Separately, Sapiens request URLs interpolated caller-supplied values directly:
`scope` (from `PH_SAPIENS_SCOPE` or config), canonical fact `keys`, and
canonical fact key path segments. Values containing spaces, `/`, `&`, `?`, `#`,
or commas could alter query structure or path routing, and could enable query
parameter injection into remote requests.

## Decision
1. **Env-first credential precedence**:
   - `resolve_api_key` (`src/ai.rs`): `PH_API_KEY` > `OPENAI_API_KEY` >
     `cfg.api_key`, ignoring blank/whitespace-only values.
   - `resolve_sapiens_token` (`src/config.rs`): `PH_SAPIENS_TOKEN` >
     `SAPIENS_TOKEN` > `cfg.sapiens_token` (unchanged).
   - `resolve_sapiens_url` / `resolve_sapiens_scope` remain env-first as defined
     in ADR-0005; `sapiens_url` still requires `sapiens_enabled = true`.
2. **No secrets written to `config.json`**:
   - `PhConfig::api_key` and `PhConfig::sapiens_token` are marked
     `#[serde(skip_serializing)]` with `deserialize_with = "deserialize_legacy_secret"`.
     Neither field appears in serialized config, regardless of in-memory value.
   - Existing configs containing `apiKey`/`api_key` or
     `sapiensToken`/`sapiens_token` remain readable (tolerant legacy load); a
     non-empty legacy value emits a one-time deprecation warning on load pointing
     to `PH_API_KEY` / `PH_SAPIENS_TOKEN`, and is never re-saved.
   - `save_config_to` continues to create the config directory and write
     `config.json` with mode `0600` on Unix.
   - `ph config set llm_api_key|api_key|sapiens_token <value>` continues to work
     in-memory for the current process but does not persist the secret.
3. **Pure-Rust URL percent-encoding** (`src/config.rs`):
   - `percent_encode_query_component` and `percent_encode_path_segment` encode
     every byte outside the RFC 3986 unreserved set (`A-Z`, `a-z`, `0-9`,
     `-`, `_`, `.`, `~`) as uppercase `%XX` UTF-8 bytes; no new C-linked or
     external dependency.
   - `get_canonical_facts` encodes `scope` and each comma-separated key before
     joining with `,`; `delete_canonical_fact` encodes `scope` and the key path
     segment; `set_canonical_fact` encodes the key path segment; `send_json`
     joins `base` and `path` via `join_url` without re-interpreting encoded
     characters.

## Consequences
- Positive: environment variables always win over stale on-disk credentials,
  and new `config.json` files contain no API keys or bearer tokens.
- Positive: caller-controlled scopes and canonical fact keys cannot inject
  query parameters or extra path segments into Sapiens requests; spaces,
  slashes, `&`, commas, and non-ASCII characters are encoded safely.
- Positive: legacy configurations still load without data loss; users get an
  actionable deprecation warning and can migrate to env vars.
- Negative: `ph config set llm_api_key` / `sapiens_token` no longer persists
  credentials across processes; users must supply them via environment
  variables.
- Neutral: `config.json` retains mode `0600` as defense in depth for other
  non-secret settings.

## Scope/Files (decision → code symbols)
- `src/ai.rs` — `resolve_api_key`, `ai::tests::resolves_api_key_from_env_first`.
- `src/config.rs` — `PhConfig::api_key`, `PhConfig::sapiens_token`,
  `deserialize_legacy_secret`, `legacy_secret_warning`, `save_config_to`,
  `percent_encode_unreserved`, `percent_encode_query_component`,
  `percent_encode_path_segment`, `join_url`, `config::tests`.
- `src/sapiens.rs` — `send_json`, `get_canonical_facts`, `set_canonical_fact`,
  `delete_canonical_fact`, `sapiens::tests`.
- `CONTEXT.md` — invariant 7 and ADR index.
- `docs/ph-manual.md` — environment variable table and `config`/`settings` guidance.
