## [2.1.1] (2026-12-24)

* 41689f9 chore(flow): complete remaining changes
* 4fcc2f3 feat(flow): T5 — Update ADR-0006 and CONTEXT.md to remove stale end-to-end redaction and every source produces consistent, safe records claims and document real ph setup installation plus ph hook opencode capture; keep CONTEXT.md under 100 lines.
* b9d8d0d feat(flow): T4 — Add an E2E test asserting ph setup <target> installs the hook and is idempotent on re-run, and update docs/hooks.md to reflect real activation.
* 3717c27 feat(flow): T3 — Make ph setup <target> (claude, codex, gemini, agy, opencode, all) actually install hook scripts from hooks/ into the target host config with idempotent merge preserving unrelated user hooks, supporting --dry-run and --force; keep print_hook_setup as fallback guidance.
* f9b4740 feat(flow): T2 — Update hooks/opencode/install.sh and docs/hooks.md to remove the hard Node/TS installation requirement (ship or fetch the shim directly) and document the ph hook opencode command used by the plugin.
* 58ca583 feat(flow): T1 — Replace spawn("ph", ["log"], ...) in hooks/opencode/ph-plugin.ts with spawn("ph", ["hook", "opencode"], ...) (the payload {tool, prompt, response, workdir, metadata} already matches run_hook stdin), surface errors under PH_DEBUG instead of silent catch blocks, and add a Rust unit test proving the plugin JSON payload is captured by run_hook.
* c26e6b5 chore(flow): complete remaining changes
* d41222f feat(flow): T5 — Document denormalized JSON postings with single-pass writes and GC, explicit paging policy, and scale limits in `docs/adr/0008-concurrency-durability-and-scale.md`, and keep `CONTEXT.md` accurate under 100 lines.
* 060158d feat(flow): T4 — Expose explicit `--limit` and `--offset` paging on `ph memory list`, `ph memory search`, `ph sessions`, and MCP `search_memories` (optional `offset` argument), migrating call sites to the paged APIs, printing an explicit truncation notice on stderr, and keeping the five-tool MCP schema plus `isError: true` behavior; add an E2E test for paging beyond the legacy default cap.
* 4d2bcb6 feat(flow): T3 — In `src/db.rs`, batch all distinct token postings for one record into a single read/modify/write pass in `record_interaction` (no repeated full-list re-read/re-serialize per token), and extend `cleanup_older_than` to remove deleted interaction IDs from `TOKEN_INDEX_TABLE` and `EMBEDDINGS_TABLE`; add unit tests asserting no orphan postings or embeddings remain after cleanup.
* 39552a2 feat(flow): T2 — In `src/db.rs`, add `search_memories_page(query, limit, offset)` and `list_sessions_page(limit, offset)` returning `Page<_>` with no hidden caps; make `search_memories` and `list_sessions` delegate to them using the legacy defaults (1000/2000) so existing callers stay compatible; add unit tests for truncation reporting.
* 10cf2b0 feat(flow): T1 — In `src/db.rs`, keep the already present `Page<T>`, `page_from_all`, and `list_recent_page`; add `list_memories_page(project_filter, limit, offset)` and `pending_memories_page(limit, offset)` returning `Page<MemoryRecord>` with `total_scanned`, `truncated`, and `next_offset`, removing the hidden 1000 cap from the paginated paths; make `pending_memories` delegate to `pending_memories_page` with the legacy 1000 cap. Add a unit test asserting `truncated` and paging past 1000 memories.
* 3366176 chore(flow): complete remaining changes
* 09b2177 feat(flow): T5 — Write `docs/adr/0008-concurrency-durability-and-scale.md` (English, standard ADR sections: Status, Date, Context, Decision, Consequences) documenting the redb single-writer concurrency model, hook capture durability, and observability counters; add its ADR index entry to `CONTEXT.md` while staying under 100 lines.
* b9309f3 feat(flow): T4b — In `src/main.rs`, preserve the real error detail when transitioning memories to `pending` (no `Err(_) => "pending"`), wire `record_dropped_capture` and `record_sync_failure` from `src/db.rs` into hook/sync failure paths and expose `dropped_captures` and `sync_failures` in `ph status` plus `PH_DEBUG` stderr diagnostics. Keep the existing counter implementation and its unit test in `src/db.rs`.
* 6bdf11b feat(flow): T4 — In `src/sapiens.rs` only, add retry with exponential backoff (up to 3 attempts) on Sapiens HTTP 5xx and request timeouts inside `send_json`; do not edit other files.
* a47fac8 feat(flow): T3 — Apply the same `PH_DEBUG`-gated diagnostics to `hooks/gemini/ph-hook.sh` and `hooks/agy/ph-hook.sh`, preserving detached execution, stdout protocol output, and POSIX `sh` compatibility.
* 9ebe918 feat(flow): T2 — Update `hooks/claude/ph-hook.sh`, `hooks/codex/ph-hook.sh`, and `hooks/opencode/ph-plugin.ts` to stop blind stderr discarding (`>/dev/null 2>&1`, ignored child stderr/error handler): keep detached fire-and-forget execution and stdout protocol output, emit structured diagnostics only when `PH_DEBUG` is set, and propagate non-zero `ph` exit in debug mode.
* 1a72dc0 feat(flow): T1 — Replace the string-matched 60x25ms busy-wait in `PhStore::open_with_redaction` with exponential backoff plus jitter over a longer bounded window (retrying redb `Database::create` lock contention/"already open" and retaining the real last error), and make `Commands::Hook` in `src/main.rs` emit a clear non-zero stderr diagnostic on open/capture failure (with `PH_DEBUG` detail) instead of swallowing it; add a unit test in `db::tests` for the open-retry path.
* dd2164d chore(flow): complete remaining changes
* 6387e07 feat(flow): T3 — Write `docs/adr/0010-credential-precedence-and-url-safety.md` (English, standard ADR sections: Status, Date, Context, Decision, Consequences, Scope/Files) documenting env-first precedence, no secrets on disk, legacy config tolerance, and URL percent-encoding; update CONTEXT.md invariant 7 and `docs/ph-manual.md` (env var table and config/set guidance), keeping CONTEXT.md under 100 lines.
* b875160 feat(flow): T2 — Add a pure-Rust percent-encoding helper (query component and URL path segment) and apply it to `scope`, `key`, `keys` (including comma-separated values), and path segments in `get_canonical_facts`, `set_canonical_fact`, `delete_canonical_fact`, and `send_json` base/path joining; add unit tests covering spaces, slashes, `&` characters, and existing mock-server request paths.
* 6e99c53 feat(flow): T1 — Make `resolve_api_key` env-first (`PH_API_KEY` > `OPENAI_API_KEY` > config) and rename/update `resolves_api_key_from_config_first` to `resolves_api_key_from_env_first` with isolated env var handling; add `#[serde(skip_serializing)]` to `PhConfig::api_key` and `PhConfig::sapiens_token` so neither is written to `config.json`, while deserializing legacy values tolerantly with a deprecation warning and preserving mode `0600` on `save_config_to`; add a unit test asserting serialized config contains no secret fields and legacy config still loads.
* 748f93d chore(flow): complete remaining changes
* 2980358 feat(flow): T6 — Write `docs/adr/0007-mandatory-redaction-and-secret-handling.md` in English with standard ADR sections (Status, Date, Context, Decision, Consequences, Scope/Files) documenting store-boundary mandatory redaction, the extended secret patterns, idempotency, and remote payload defense in depth; update invariant 4 and the shared-helper line plus ADR index in `CONTEXT.md` (stay under 100 lines); remove the stale end-to-end redaction/drift claim and outdated adapter-only description from `docs/adr/0002-local-first-capture-dedup-redaction.md`, pointing to ADR-0007.
* c7bf8d0 feat(flow): T5 — Defense in depth: redact text in `sapiens::propose_memory` and centrally in `sapiens::send_json` (all outgoing JSON bodies, including `search_memories` queries and `set_canonical_fact` values) under `cfg.redact_secrets`, without touching `bearer_auth`. Extend `tests/e2e.rs::e2e_remote_push_analyze_and_semantic_search_with_mock_servers` so the mock server captures request bodies for `remote push` (starred interaction summary and pending memory) and asserts no raw secret appears in any outgoing body.
* 7ff9134 feat(flow): T4 — Extend `tests/e2e.rs::e2e_memory_lifecycle_context_and_mcp_stdio` with assertions that a credential (e.g. `sk-proj-...`) sent to `ph memory add` and MCP `save_memory` is replaced with `[REDACTED]` in `ph memory list`/`show`, `ph context`, MCP `search_memories`/`save_memory` responses, and any Sapiens propose payload captured by a mock server, while ordinary memory text remains intact.
* f52913b feat(flow): T3 — (B) Migrate all `PhStore::open` call-sites in `src/main.rs` to `PhStore::open_with_config(..., &cfg)` so `cfg.redact_secrets` governs store redaction; keep adapter-level `redact_secrets` in `src/hook.rs::run_hook` and `src/importer.rs::{import_tool, wrap_tool}` but ensure double redaction with the store boundary is idempotent and preserves surrounding text. Ensure `Commands::Memory(MemoryCmd::Add)`, `Commands::Analyze { save }`, and `mcp::save_memory` redact text before `sapiens::propose_memory` and persist through the redacting `add_memory` path so `sync_status` matches stored redacted content; keep `sensitivity == "sensitive"` auto-sync skip intact.
* 7dfbc2f feat(flow): T2 — (Store-boundary enforcement) Inside `PhStore::record_interaction`, redact `prompt` and `response` when `self.redact_secrets` is true **before** `compute_capture_hash`, token-index construction, and persistence; inside `PhStore::add_memory`, redact `content` under the same flag before building `MemoryRecord` and persisting. Add unit tests asserting identical `capture_hash` for raw vs pre-redacted input, no secret in stored `Interaction`/`MemoryRecord`/`TOKEN_INDEX_TABLE`, double redaction does not corrupt text, and `redact_secrets = false` disables store redaction.
* 83f962a feat(flow): T1 — (A) Extend `db::redact_secrets` patterns beyond `sk-`, `ghp_`, `glpat-`, `xoxb-`, `AIza` to cover `sk-proj-`, `github_pat_`, `xox[pbr]-`, `AKIA[0-9A-Z]{16}`, `Bearer <token>`, and `-----BEGIN ... PRIVATE KEY-----` blocks with format/length constraints so ordinary tokens are preserved; make replacement idempotent (`redact_secrets(redact_secrets(x)) == redact_secrets(x)`). Add a `redact_secrets: bool` field to `PhStore` (default `true` in `PhStore::open`) and a new `PhStore::open_with_config(path, &PhConfig)` constructor, leaving existing `PhStore::open` signature and `record_interaction`/`add_memory` signatures unchanged. Add unit tests for new patterns, no false positives, and idempotency.
* 106629b chore(flow): complete remaining changes
* 5dde8b4 feat(flow): T5 — Analisi adapter di cattura e integrazioni hook: `src/hook.rs`, `src/importer.rs`, script `hooks/*/ph-hook.sh` e plugin OpenCode; verificare funnel su `record_interaction`, posizione e configurabilità della redazione, gestione silenziosa degli errori, coerenza tra `ph setup`/`docs/hooks.md` e integrazioni reali (es. `ph log` nel plugin OpenCode vs comandi esistenti)
* ed9d3ec feat(flow): T2 — Audit di ADR-0001..0006 (stato, decisione, conseguenze, file dichiarati) e costruzione della matrice decisione → simboli reali del codice, evidenziando drift (es. `embed` vs `embed-all`, layering env di `resolve_sapiens_scope`, garanzia di redazione end-to-end, confini dei cinque tool MCP)
* 51eb6a7 feat(flow): T1 — Inventario del layer di contesto e documentazione: estrarre vincoli, invarianti di dominio, entry point, helper condivisi e affermazioni verificabili (es. "startup <5ms", "config 0600", "zero Node/SQLite") come baseline per il confronto con il codice
* 1d9d597 ci(release): align release workflow with flow and add Makefile version target
* 3e0d47b chore(flow): complete remaining changes
* 0fd93b9 chore(flow): track PROGRESS.md so context-layer verify filter passes
* ab49c36 feat(flow): T4 — Rewrite `CONTEXT.md` (replace, not append) covering architecture, modules/entry points, shared helpers (reuse first), domain/safety invariants, and ADR-0001..0006 index, staying under 100 lines
* 8d95ae6 feat(flow): T3 — Add ADR-0005 (optional external Sapiens remote with pending-sync fallback) and ADR-0006 (hook/import/wrap capture adapters for AI CLIs)
* c5a5e83 feat(flow): T2 — Add ADR-0003 (in-DB BM25 inverted index + optional embeddings with RRF hybrid search) and ADR-0004 (MCP stdio server exposing 5 JSON-RPC tools)
* e7cca73 feat(flow): T1 — Create `docs/adr/` with ADR-0001 (pure-Rust single binary, redb embedded store, no C deps) and ADR-0002 (local-first capture with SHA-256 dedup + secret redaction)
* 19e3570 feat: commit pending main.rs, e2e and manual updates

## [2.1.0] (2026-12-03)

* 0d583e8 feat: integrate Sapiens deterministic canonical facts in ph CLI and context

# [2.0.0](https://github.com/gi4nks/ph/compare/v1.11.0...v2.0.0) (2026-12-02)


### Breaking Changes

* **Pure-Rust rewrite**: replaced TypeScript/Node.js runtime, SQLite (`better-sqlite3`), and `sqlite-vec` with a single zero-C Rust binary backed by `redb` (`~/.ph/ph.redb`) and `rustls`.

### Features

* **Storage & Search**: `redb` ACID store with SHA-256 `capture_hash` deduplication, secret redaction, pure-Rust BM25 inverted index, local vector embeddings (`ph embed-all`), and Reciprocal Rank Fusion (`ph search --semantic`).
* **Setup & Config**: added `ph version`, interactive `ph setup` wizard (`~/.ph/config.json`, mode `0600`), `ph settings` alias, and provider-free OpenAI-compatible `endpoint` + `api_key` + `model` configuration.
* **Capture, Import & Wrapper**: `ph hook <tool>` (`--cwd` / `--workdir`), `ph import <claude|codex|gemini|agy|opencode|all>`, and `ph wrap <tool>` / direct external CLI wrapping.
* **AI Analysis**: `ph models` and `ph analyze <id> [--save]` with reasoning-model support (`think: false`, `enable_thinking: false`, `reasoning_content` fallback).
* **Optional Sapiens Remote**: added `sapiens_enabled` toggle (`ph sapiens on|off`), offline `pending` memory queue (`ph memory sync|retry`), `ph remote status|push`, and `ph context` integration.
* **Inspection, Maintenance & MCP**: styled `ph status` and `ph config`, `ph sessions`, `ph timeline`, `ph export`, `ph vacuum`, and 5-tool JSON-RPC 2.0 `ph mcp` stdio server.

# [1.11.0](https://github.com/gi4nks/ph/compare/v1.10.0...v1.11.0) (2026-11-21)


### Features

* harden OSS defaults, unify hooks, and upgrade storage to schema v6 ([83ade90](https://github.com/gi4nks/ph/commit/83ade90e57c2c8c4c30f3e057f9d83ca81d7ac30))

# [1.10.0](https://github.com/gi4nks/ph/compare/v1.9.0...v1.10.0) (2026-11-09)


### Features

* improve interaction detail readability ([a8d96c4](https://github.com/gi4nks/ph/commit/a8d96c417c4a30bb9361ee46420980a03da8397b))
* standardize AI provider config and detail output ([6111323](https://github.com/gi4nks/ph/commit/611132365fc9ec5a930ab0a0d04f7d4f51892447))

# [1.9.0](https://github.com/gi4nks/ph/compare/v1.8.0...v1.9.0) (2026-10-25)


### Features

* add automatic shared PH memory capture ([bd1c37b](https://github.com/gi4nks/ph/commit/bd1c37beadcb10a3bac2d20442436d3700fd5528))

# [1.8.0](https://github.com/gi4nks/ph/compare/v1.7.0...v1.8.0) (2026-10-24)


### Bug Fixes

* harden PH capture, recall, and synchronization ([0e65743](https://github.com/gi4nks/ph/commit/0e657438bc2e59f2dcf14dd73e02882c29bfa390))


### Features

* add operational memory and consolidate architecture ([39aeae5](https://github.com/gi4nks/ph/commit/39aeae507a6bab93c8d1ff49555b82fb7fc9fc37))
* make PH capture setup automatic ([35aad32](https://github.com/gi4nks/ph/commit/35aad321730dd8f1b04665af890e60e8c75a56e9))
* simplify PH command-line workflow ([05b5ea7](https://github.com/gi4nks/ph/commit/05b5ea7202d55a05c277eafc6e2b51b1913f5063))

# [1.7.0](https://github.com/gi4nks/ph/compare/v1.6.0...v1.7.0) (2026-10-18)


### Features

* integrate Wise providers in ph ([4f8094e](https://github.com/gi4nks/ph/commit/4f8094e506430f43a96eaca299c6fc85a65870a9))

# [1.6.0](https://github.com/gi4nks/ph/compare/v1.5.0...v1.6.0) (2026-10-09)


### Features

* publish current ph snapshot against GitHub main ([943ced9](https://github.com/gi4nks/ph/commit/943ced97aa63e1c183ac029ae76833583559ce98))

# [1.4.0](https://github.com/gi4nks/ph/compare/v1.3.2...v1.4.0) (2026-05-16)


### Bug Fixes

* remove provenance from publishConfig, restore scope+npm ci in release workflow ([734df6c](https://github.com/gi4nks/ph/commit/734df6cf53b15ff661ad95c530a897a802571ecc))


### Features

* v2.0.0 — HTTP server, remote sync, MCP prompt tools, OpenCode plugin ([a9c0b03](https://github.com/gi4nks/ph/commit/a9c0b032b91275edfb8948c7d136d93eb734fa12))

# Changelog

All notable changes to this project will be documented in this file. See [standard-version](https://github.com/conventional-changelog/standard-version) for commit guidelines.

### [2.0.1](https://github.com/gi4nks/ph/compare/v1.3.2...v2.0.1) (2026-05-16)


### Features

* v2.0.0 — HTTP server, remote sync, MCP prompt tools, OpenCode plugin ([a9c0b03](https://github.com/gi4nks/ph/commit/a9c0b032b91275edfb8948c7d136d93eb734fa12))


### Bug Fixes

* remove provenance from publishConfig, restore scope+npm ci in release workflow ([734df6c](https://github.com/gi4nks/ph/commit/734df6cf53b15ff661ad95c530a897a802571ecc))

## [2.0.0](https://github.com/gi4nks/ph/compare/v1.3.2...v2.0.0) (2026-05-16)


### ⚠ BREAKING CHANGES

* **cli:** major refactor of cli.ts into command modules. All commands keep the same interface but the internal architecture changed significantly.

### Features

* **server:** `ph server` — HTTP REST server (zero deps, Node http module). Endpoints: /health, /api/prompts/search, /api/prompts/by-id, /api/prompts/semantic, /api/sync/push, /api/sync/pull, /api/memories/search, /api/memories/summary, /api/stats
* **remote:** `ph remote push|pull|status` — sync prompts across laptops. Dedup via sha256(tool|prompt|response). Background push on each `ph log`.
* **mcp:** `search_prompts`, `get_prompt`, `search_prompts_semantic` tools for querying raw prompt history via MCP
* **config:** `remote-url`, `remote-api-key` config keys + `PH_REMOTE_URL` env var support
* **opencode:** native importer (`ph import opencode`) + real-time plugin hook

### Before continuing with the commit, show me the current state and check that it looks good.


## [1.3.0](https://github.com/gi4nks/ph/compare/v1.2.0...v1.3.0) (2026-04-12)

## [1.2.0](https://github.com/gi4nks/ph/compare/v1.1.2...v1.2.0) (2026-04-06)


### Features

* add cleanup-reusability command for strategic database cleanup ([efeefec](https://github.com/gi4nks/ph/commit/efeefec2552a850cae275925b5c64f0542eac8bf))
* use AppHeader and AppFooter from @gi4nks/ink ([bc48011](https://github.com/gi4nks/ph/commit/bc480119d4509d02926a698531e84ecf14cd05d5))

### [1.1.2](https://github.com/gi4nks/ph/compare/v1.1.1...v1.1.2) (2026-03-28)

### [1.1.1](https://github.com/gi4nks/ph/compare/v1.1.0...v1.1.1) (2026-03-28)


### Features

* **hooks:** improve portability and update documentation ([861f0ac](https://github.com/gi4nks/ph/commit/861f0ac6b62d91881af11d0a488b3e6d688c6f5b))

## [1.1.0](https://github.com/gi4nks/ph/compare/v1.0.1...v1.1.0) (2026-03-28)


### Features

* add database maintenance commands (cleanup --days and vacuum) ([5657b14](https://github.com/gi4nks/ph/commit/5657b1424b582228516118be25021a60309025c7))

### [1.0.1](https://github.com/gi4nks/ph/compare/v1.0.0...v1.0.1) (2026-03-28)


### Features

* add github packages workflow ([5185983](https://github.com/gi4nks/ph/commit/5185983b8fecd7be1ee8db6e821c675007571654))

## 1.0.0 (2026-03-28)


### Features

* initial commit ([3803d81](https://github.com/gi4nks/ph/commit/3803d816ecf06ca0068f541a67a148d4c67215a2))
