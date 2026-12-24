# ph User Manual

## Setup & Configuration

- `ph setup` — Run the interactive configuration wizard (`~/.ph/config.json`, mode `0600`).
- `ph setup <claude|codex|gemini|agy|opencode|all>` — Print hook integration paths.
- `ph version` — Print version, active model & endpoint, database path, and Sapiens status.
- `ph config` / `ph settings` — Print resolved configuration.
- `ph config set <key> <value>` / `ph settings set <key> <value>` — Update unified keys (aligned with `lens`): `llm_endpoint` (`endpoint`), `llm_model` (`model`), `llm_embed_model` (`embed_model`), `llm_api_key` (`api_key`), `storage_db_path` (`db_path`), `security_redact_secrets` (`redact_secrets`), `sapiens_enabled`, `sapiens_auto_sync`, `sapiens_url`, `sapiens_scope`, `sapiens_token`.
- Credentials are **env-first** and never written to `config.json`: set `PH_API_KEY` (or `OPENAI_API_KEY`) and `PH_SAPIENS_TOKEN` (or `SAPIENS_TOKEN`) in your environment instead of `ph config set llm_api_key` / `sapiens_token`. Legacy `apiKey` / `sapiensToken` entries in an existing `config.json` still load as a fallback with a deprecation warning, but are not re-saved. `config.json` keeps mode `0600`, and Sapiens scopes and canonical fact keys are percent-encoded in URLs.

### Environment Variables

| Variable | Effect |
|---|---|
| `PH_HOME` | Override config & data directory (default `~/.ph`) |
| `PH_DB` | Override database file path (default `~/.ph/ph.redb`) |
| `PH_API_KEY` / `OPENAI_API_KEY` | OpenAI-compatible API key (`PH_API_KEY` wins; both override `config.json`) |
| `PH_SAPIENS_URL` / `SAPIENS_URL` | Override Sapiens base URL (when `sapiens_enabled` is true; `PH_SAPIENS_URL` wins) |
| `PH_SAPIENS_TOKEN` / `SAPIENS_TOKEN` | Override Sapiens bearer token (`PH_SAPIENS_TOKEN` wins; both override `config.json`) |
| `PH_SAPIENS_SCOPE` | Override Sapiens scope (default `personal`; percent-encoded in requests) |

## Capture & Import

- `ph hook <tool> [--prompt <text>] [--response <text>] [--cwd <dir>]`
- `ph import <tool|all> [--path <file_or_dir>] [--dry-run]`
- `ph wrap <tool> [args...]` (or `ph <tool> [args...]`)

## Search & Inspection

- `ph search [query] [--project <name>] [--all] [--tool <name>] [--limit <n>] [--semantic] [--json]`
- `ph show <id> [--prompt] [--full] [--json]`
- `ph last [limit] [--project <name>] [--all] [--tool <name>]`
- `ph sessions [limit] [--project <name>] [--all]`
- `ph timeline [limit] [--project <name>] [--all]`
- `ph star <id>` — Toggle star on an interaction (starred records are protected from `ph cleanup`).
- `ph export [--format md|json] [--project <name>] [--all] [--out <file>]`
- `ph cleanup [--days <n>] [--dry-run]` — Delete non-starred interactions older than `n` days (default `90`).
- `ph vacuum` — Compact the `redb` database file.

## AI Analysis & Embeddings

- `ph models` — List available models from the configured endpoint.
- `ph analyze <id> [--save] [--json]` — Summarize an interaction and extract tags + memory candidate (`--save` stores it locally and syncs to Sapiens if enabled).
- `ph embed-all [--project <name>] [--all] [--limit <n>]` — Generate local embeddings for `ph search --semantic`.

## Memories, Context & Optional Sapiens Remote

- `ph memory add <content> [--project <name>] [--kind <k>] [--scope <s>] [--sensitivity normal|sensitive]`
- `ph memory list [--project <name>] [--all] [--limit <n>]`
- `ph memory search <query> [--project <name>] [--limit <n>]`
- `ph memory show <id>` / `forget <id>` / `restore <id>` / `undo <id>`
- `ph memory sync` / `ph memory retry` — Flush pending memory writes to Sapiens.
- `ph sapiens on | off | url <url> | scope <scope> | token <tok> | test | search <q> | remember <text> | facts [--keys k1,k2] | fact-set <key> <value...> | fact-del <key>`
- `ph remote status` — Show Sapiens connectivity, pending memories, and unsynced starred interactions.
- `ph remote push [--project <name>] [--all]` — Push pending memories and unsynced starred interactions to Sapiens.
- `ph context [query] [--project <name>] [--budget <chars>] [--json]`
- `ph status` / `ph doctor` / `ph mcp`
