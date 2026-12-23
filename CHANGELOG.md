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
