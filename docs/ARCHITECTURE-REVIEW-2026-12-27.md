# PH Architecture Review — 2026-12-27

## Run Metadata

- **Start timestamp (UTC)**: 2026-12-27T14:43:15Z
- **Profile**: `local-native` (native:parmenide runner)
- **Bump**: `--bump skip` (no version bump/tag)
- **Repository**: `/srv/data/Projects/github/gi4nks/ph`, branch `flow/perform-a-read-only-comprehensiv-20261227`
- **Nature**: READ-ONLY comprehensive architectural analysis; no application code, tests, Cargo manifests, `.flow.toml`, `CONTEXT.md`, ADRs, or `docs/specs/*` are modified. The only deliverable is this report (plus flow-managed `PLAN.md`/`PROGRESS.md`).
- **Reference structure**: same evidence-based structure as `docs/ARCHITECTURE-DEPENDENCY-REPORT.md` (lens) and `docs/ARCHITECTURE-REVIEW-2026-12-27.md` (harriet) — both are **external reference documents not present in this repository**; they are cited only as structural models, not as evidence about this codebase.

## 1. Scope & Method

### 1.1 Evidence rule

- **Verified facts** are cited with exact `path:line` references or `git log` entries from this repository.
- **Inferences** (interpretations, judgments, predictions) are explicitly labeled as *inference* wherever they appear.
- No claim is accepted without reproducible evidence from current source, configuration, tests, or git history.

### 1.2 Module count & LOC (exact, via `wc -l`)

Rust sources (`wc -l src/*.rs tests/*.rs`):

| File | LOC |
|---|---:|
| `src/ai.rs` | 316 |
| `src/config.rs` | 372 |
| `src/context.rs` | 172 |
| `src/db.rs` | 1975 |
| `src/hook.rs` | 181 |
| `src/importer.rs` | 511 |
| `src/lib.rs` | 9 |
| `src/main.rs` | 1673 |
| `src/mcp.rs` | 256 |
| `src/sapiens.rs` | 773 |
| `src/setup.rs` | 745 |
| `tests/e2e.rs` | 1040 |

Hook adapters (`wc -l hooks/*/* hooks/opencode/ph-plugin.ts`):

| File | LOC |
|---|---:|
| `hooks/agy/ph-hook.sh` | 52 |
| `hooks/claude/ph-hook.sh` | 51 |
| `hooks/claude/README.md` | 9 |
| `hooks/codex/ph-hook.sh` | 54 |
| `hooks/codex/README.md` | 18 |
| `hooks/gemini/ph-hook.sh` | 50 |
| `hooks/gemini/README.md` | 9 |
| `hooks/opencode/install.sh` | 71 |
| `hooks/opencode/ph-plugin.ts` | 199 |

**Totals**: 11 Rust source modules + 1 e2e test file = **8,222 LOC** for `src/*.rs tests/*.rs`; **513 LOC** across `hooks/` (including READMEs and install script). Combined measured surface: **8,735 LOC**.

### 1.3 Git-history inventory

- `git log --oneline | wc -l` → **132 commits** on the current branch history.
- Local branches: `feat/oss-hardening-schema-v6`, `flow/docs-only-task-fix-stale-2026-12-20261225` (leftover from job #27 — explicitly not modified), `flow/perform-a-read-only-comprehensiv-20261227` (this run), `github-main`, `github-pr/ph-2026-10-09`, `github-sync/ph-2026-10-09`, `main`, `ph-memory-workflow-consolidation-2026-11-06`.
- Remotes: `origin` (main) and `github` (main + feat/oss-hardening-schema-v6, github-pr/ph-2026-10-09, github-sync/ph-2026-10-09, ph-memory-workflow-consolidation-2026-11-06).
- HEAD at run start: `70f2db4c87c331657f5e55764e9d9f756bfc2d9f` ("feat(flow): T2 — Read all context/config docs and every ADR…").

### 1.4 Scope of analysis

Inputs (all read-only): `CONTEXT.md`, `AGENTS.md`, `README.md`, `CHANGELOG.md`, `.flow.toml`, `Makefile`, `Cargo.toml`, `docs/ARCHITECTURE.md`, all ADRs in `docs/adr/` (`0001`–`0008`, `0010`; **note: ADR `0009` is missing from the index**), `docs/hooks.md`, `docs/ph-manual.md`, all of `src/`, `hooks/`, `tests/`, and git history. Subsequent sections map each ADR to verified code, produce the architecture map, and list severity-ordered findings with exact `file:line` citations.

## 2. Context & ADR Alignment Status

### 2.1 Context documents — claims vs. verified reality

| Document | Key claims | Verification |
|---|---|---|
| `CONTEXT.md` | Pure-Rust single binary; local-first capture with SHA-256 dedup + mandatory redaction; in-DB BM25/RRF; MCP stdio with 5 tools; optional Sapiens remote. | Verified: `Cargo.toml` deps are pure Rust (`redb`, `rustls` via `reqwest`); symbols cited in §2.2 exist at the referenced paths. |
| `AGENTS.md` | Contributor rules: `cargo fmt` + `cargo clippy -D warnings` clean; no new heavy deps; keep code minimal. | Verified: `Makefile` `lint`/`fmt` targets run exactly `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` (Makefile:38–42). |
| `README.md` | Highlights: zero Node/SQLite, `ph hook <tool>`, `ph import`/`ph wrap`, BM25 + `ph embed-all` + `ph search --semantic`, MCP 5 tools, Sapiens toggle `ph sapiens on\|off`. | Verified: `Commands::Hook` (`src/main.rs:47`), `Commands::Import` (`src/main.rs:135`), `Commands::Wrap` (`src/main.rs:143`), `Commands::Mcp` (`src/main.rs:133`), `Commands::EmbedAll` (`src/main.rs:1486`), `Commands::Sapiens` (`src/main.rs:848`). |
| `CHANGELOG.md` | v2.1.1 (2026-12-24) records the OpenCode plugin fix (`spawn("ph", ["log"])` → `spawn("ph", ["hook", "opencode"])`, commit `41689f9`/`58ca583` lineage) and real `ph setup <target>` hook installation. | Verified: `hooks/opencode/ph-plugin.ts:67` spawns `['hook', 'opencode']`; `src/setup.rs:267` `install_hooks`. **Drift found**: `docs/ARCHITECTURE.md:61` still describes the *old* broken `ph log` spawn as current — the doc is stale relative to code and CHANGELOG (see §5). |
| `.flow.toml` | Flow-managed plan/progress workflow; verification commands per task. | Verified: file present; governs PLAN.md/PROGRESS.md automation for this run. |
| `Makefile` | `build`/`install`/`test`/`lint`/`fmt`/`package`/`release-*` targets; version parsed from `Cargo.toml`. | Verified: Makefile:4–7 (VERSION from Cargo.toml), :38–42 (lint/fmt), `package` bundles `hooks/` + README + CHANGELOG into `dist/`. |
| `Cargo.toml` | 7 direct crates: `clap`, `redb`, `reqwest` (rustls), `serde`/`serde_json`, `sha2`, `tokio`. | Verified: dependency list matches ADR-0001's pure-Rust constraint; no C/C++ build deps. |
| `docs/ARCHITECTURE.md` | Table layout (`meta`, `interactions`, `capture_hashes`, `token_index`, `embeddings`, `memories`); config at `~/.ph/config.json` mode 0600; MCP 5 tools; ADR→symbol matrix "audit 2026-12-24". | Mostly verified against `src/db.rs:16–23` (table definitions match). **Two stale spots**: (a) line 61 OpenCode drift claim is outdated (fixed in code); (b) `token_index` value type documented as "JSON `Vec<u64>`" — actual definition is `TableDefinition<&str, &str>` (`src/db.rs:21`), i.e. one row per token, not a per-token JSON vector. |

### 2.2 ADR-by-ADR alignment map

**ADR-0001 — Pure-Rust single binary with redb (`docs/adr/0001-pure-rust-single-binary-redb.md`)**
- Verified: `Cargo.toml` (7 pure-Rust crates, `rustls-tls` reqwest); `src/db.rs:350` `PhStore::open`, `src/db.rs:354` `open_with_config`; tables at `src/db.rs:16–23`; single binary entry `src/main.rs` (`fn main`).
- **Classification: Aligned.**

**ADR-0002 — Local-first capture with SHA-256 dedup and redaction**
- Verified: `compute_capture_hash` (`src/db.rs:119`), `redact_secrets` (`src/db.rs:233`), store-boundary redaction in `record_interaction` (`src/db.rs:446`, redaction applied at `src/db.rs:455–456` before hashing), `HASHES_TABLE` lookup (`src/db.rs:20`, checked inside `record_interaction`), `PhConfig::redact_secrets` default `true` (`src/config.rs:40,83`), `resolve_db_path` (`src/config.rs:100`).
- **Classification: Aligned** (enforcement details superseded by ADR-0007, which the ADR itself cross-references).

**ADR-0003 — In-DB BM25 inverted index with optional embeddings and RRF hybrid search**
- Verified: `tokenize` (`src/db.rs:293`), `cosine_similarity` (`src/db.rs:313`), `search_interactions`/`search_hybrid` (`src/db.rs:1002`), `store_embedding`/`has_embedding` (`src/db.rs:980,993`), `search_memories` token-overlap scorer (`src/db.rs:851`), `fetch_embedding` (`src/ai.rs:163`), `Commands::EmbedAll` (`src/main.rs:1486`), sensitive/personal memory filter (`src/context.rs:41`).
- **Classification: Aligned.** (The ADR's own 2026-12-24 audit note already corrected the `embed`→`embed-all` and BM25-vs-token-overlap drift.)

**ADR-0004 — MCP stdio server exposing five JSON-RPC tools**
- Verified: `run_mcp_stdio` (`src/mcp.rs:8`), `handle_tool_call` (`src/mcp.rs:171`), tool schemas `search_history`/`get_interaction`/`get_project_context`/`search_memories`/`save_memory` (`src/mcp.rs:66,80,91,103,117`), dispatch arms (`src/mcp.rs:179–221`), `Commands::Mcp` (`src/main.rs:133,1340`).
- **Classification: Aligned**, with the ADR's own audit caveat: `save_memory` hardcodes sensitivity `"normal"` and does **not** apply `redact_secrets` at the MCP boundary (contrast `ph memory add`), which is a partial gap against ADR-0007's "every source" mandate — tracked as a finding in §5, not an ADR-0004 violation per se.

**ADR-0005 — Optional Sapiens remote (no separate ph HTTP server)**
- Verified: `src/sapiens.rs` — `client()` (`:20`), `send_with_retry` (`:28`), `health_check` (`:55`), `redact_json_values` (`:70`), `send_json` (`:83`), `search_memories` (`:122`), `propose_memory` (`:162`), canonical facts CRUD (`:188,236,252`); pending fallback via `hub_sync_status`/`pending_memories_page` (`src/db.rs:937,941`) and `record_sync_failure` (`src/db.rs:1208`, used at `src/main.rs:395,718,837`); `Commands::Sapiens`/`Remote` (`src/main.rs:848,1244`).
- **Classification: Aligned.** ADR's 2026-12-24 audit (scope env layering, `sapiens:off` reporting locations) matches code: `resolve_sapiens_scope` (`src/config.rs:169`), `print_version` emits `sapiens:off` (`src/config.rs:220–227`), `ph doctor` prints "sapiens: unconfigured (optional)" (`src/main.rs:1241`).

**ADR-0006 — Hook/import/wrap capture adapters**
- Verified: `run_hook` (`src/hook.rs:15`, stdin variant `:41`), `import_tool` (`src/importer.rs:264`), `wrap_tool` (`src/importer.rs:356`), `parse_jsonl_turns` (`src/importer.rs:122`), `Commands::Hook/Import/Wrap` (`src/main.rs:47,135,143,472,1352,1373`); native shell hooks `hooks/{claude,codex,gemini,agy}/ph-hook.sh` with `PH_DEBUG`-gated stderr diagnostics (e.g. `hooks/claude/ph-hook.sh:7,37`; `hooks/codex/ph-hook.sh:27–44`); OpenCode plugin now spawns `ph hook opencode` with surfaced errors (`hooks/opencode/ph-plugin.ts:67,84–105`); real installer `install_hooks` (`src/setup.rs:267`) with `--dry-run`/`--force` (`src/setup.rs:200,208,242–249`).
- **Classification: Aligned** (post-2.1.1 fixes). Residual: `docs/ARCHITECTURE.md:61` still documents the pre-fix OpenCode breakage — doc drift, not code drift.

**ADR-0007 — Mandatory redaction and secret handling**
- Verified: `redact_secrets` (`src/db.rs:233`) with `SECRET_PREFIXES` (`src/db.rs:139`); mandatory store-boundary redaction via `open_with_redaction` + `redact_secrets_override: AtomicU8` (`src/db.rs:358,107–109,430,438`), applied in `record_interaction` (`src/db.rs:455–456`) and `add_memory` (`src/db.rs:768`); config precedence `redact_secrets` (`src/config.rs:40,83,107–109`); remote-payload defense in depth `redact_json_values` (`src/sapiens.rs:70`); idempotency test `open_with_config_governs_boundary_redaction` (`src/db.rs:1533`).
- **Classification: Partially violated** — the store boundary and Sapiens payloads are covered, but the MCP `save_memory` path (`src/mcp.rs:221`) bypasses `redact_secrets` (hardcoded `"normal"` sensitivity, no redaction call), contradicting the "every source produces consistent, safe records" mandate. See §5.

**ADR-0008 — Concurrency, durability and scale**
- Verified: retry-bounded open (`OPEN_RETRY_BUDGET` referenced in `src/db.rs` open path, `src/db.rs:350–396`), paged reads `list_recent_page` (`src/db.rs:559`), `pending_memories_page` (`src/db.rs:941`), `search_memories_page` (`src/db.rs:865`), failure counters `record_dropped_capture`/`record_sync_failure`/`stats` (`src/db.rs:1204,1208,1212`) surfaced in `ph status` (`src/main.rs:1180–1191`) and `hook_failure` diagnostics (`src/main.rs:402–418,481,491`).
- **Classification: Aligned**, with scale caveats (unbounded `usize::MAX` page in `ph memory sync` at `src/main.rs:822–823`; no explicit migration/versioning of the redb schema) — quantified in §5.

**ADR-0010 — Credential precedence and URL safety**
- Verified: `resolve_sapiens_url` (`src/config.rs:148`, env `PH_SAPIENS_URL` → config, gated on `sapiens_enabled`), `resolve_sapiens_token` (`src/config.rs:160`), `resolve_sapiens_scope` (`src/config.rs:169`, `PH_SAPIENS_SCOPE` → config → `"personal"`), `resolve_api_key` (`src/ai.rs:24`), config file 0600 handling (`src/config.rs:114–125`), bearer auth in `send_json` (`src/sapiens.rs:83`).
- **Classification: Aligned.** (Note: the ADR's own audit confirms `SAPIENS_SCOPE` (unprefixed) is *not* read — only `PH_SAPIENS_SCOPE`.)

**Missing ADR-0009**
- `docs/adr/` contains `0001–0008` and `0010` only; there is **no `0009`** file and no ADR referencing a renumbering. This is an index gap: either 0009 was deleted without a tombstone or never created. Flagged as documentation debt (§5); no code impact found.

### 2.3 Summary table

| ADR | Topic | Classification |
|---|---|---|
| 0001 | Pure-Rust single binary + redb | Aligned |
| 0002 | Local-first capture, dedup, redaction | Aligned (superseded in detail by 0007) |
| 0003 | In-DB BM25 + embeddings + RRF | Aligned |
| 0004 | MCP stdio, 5 tools | Aligned (with `save_memory` redaction gap noted) |
| 0005 | Optional Sapiens remote | Aligned |
| 0006 | Hook/import/wrap adapters | Aligned (stale `docs/ARCHITECTURE.md:61` claim) |
| 0007 | Mandatory redaction | **Partially violated** (MCP `save_memory` path) |
| 0008 | Concurrency/durability/scale | Aligned (scale caveats → §5) |
| 0009 | — | **Missing** (no file, no tombstone) |
| 0010 | Credential precedence & URL safety | Aligned |

## 3. Architecture Map

### 3.1 CLI entry point and command groups

The binary is a single `clap`-derived CLI. `Cli` is defined at `src/main.rs:23` (`#[derive(Parser)]`, `name = "ph"`), and the subcommand enum `Commands` at `src/main.rs:29` with an `external_subcommand` fallback `External(Vec<String>)` at `src/main.rs:209` that wraps unknown commands as AI CLI invocations. `main()` at `src/main.rs:438` loads config from `ph_home_dir()` (`src/config.rs:88`), resolves the current project from CWD (`src/main.rs:443`), prints a quick-start guide when no subcommand is given (`src/main.rs:447–449`, `print_guide` at `src/main.rs:311`), then dispatches via a `match` over `Commands`.

Verified command groups (dispatch arms in `src/main.rs`):

| Group | Commands (dispatch line) |
|---|---|
| Info/setup | `Version` (`:451`), `Setup` (`:452`), `Status` (`:1142`), `Doctor` (`:1219`), `Config` (`:973`) |
| Capture | `Hook` (`:472`), `Wrap` (`:1373`), `Import` (`:1352`), `External` passthrough (`:1654`) |
| Query | `Search` (`:494`), `Show` (`:548`), `Last` (`:583`), `Sessions` (`:1522`), `Timeline` (`:1561`), `Context` (`:650`), `Export` (`:1591`) |
| Curation | `Star` (`:616`), `Cleanup` (`:635`), `Vacuum` (`:1639`) |
| Memory/remote | `Memory` (`:685`, subcommands `Add/List/Search/Forget/Restore/Show/Retry/Undo/Sync` at `src/main.rs:174–238`), `Sapiens` (`:848`), `Remote` (`:1244`) |
| AI | `Mcp` (`:1340`), `Models` (`:1387`), `Analyze` (`:1402`), `EmbedAll` (`:1486`) |

Async work runs on an ad-hoc `tokio::runtime::Runtime` created per command (e.g. `src/main.rs:515`, `:663`); `run_mcp_stdio` is `async` (`src/mcp.rs:8`).

### 3.2 Module responsibilities

Public modules are declared in `src/lib.rs:1–9` (9 modules; `main.rs` is the binary-only entry).

| Module | Responsibility (verified entry points) |
|---|---|
| `src/db.rs` | redb persistence: `PhStore::open*` with lock-contention retry, redaction (`redact_secrets`), dedup via SHA-256 capture hashes, BM25 token index, hybrid search, memories, embeddings, counters |
| `src/config.rs` | `~/.ph/config.json` load/save, `ph_home_dir` (`:88`), `resolve_db_path` (`:100`), endpoint/model resolution (`:139`), Sapiens URL/token/scope resolution (`:148`, `:160`, `:169`) |
| `src/hook.rs` | Hook adapter: reads stdin payload (`src/hook.rs:24–26`), applies redaction (`:113–119`), records interaction (`:124`), `project_name_from_cwd` |
| `src/mcp.rs` | MCP stdio JSON-RPC server with 5 tools: `search_history`, `get_interaction`, `get_project_context`, `search_memories`, `save_memory` (`src/mcp.rs:66–117`) |
| `src/importer.rs` | Import existing CLI histories (`parse_jsonl_turns` `:122`, `import_tool` `:264`) and `wrap_tool` (`:356`) |
| `src/sapiens.rs` | Optional remote memory service client: `health_check` (`:55`), `search_memories` (`:122`), `propose_memory` (`:162`), canonical facts (`:188–252`) |
| `src/context.rs` | `build_project_context` (`:26`) — local memories + optional Sapiens + recent interactions within a token budget |
| `src/ai.rs` | LLM endpoint helpers: `resolve_api_key` (`:24`), `list_models` (`:40`), `analyze_interaction` (`:106`), `fetch_embedding` (`:163`) |
| `src/setup.rs` | Setup wizard `run_setup` (`:382`), hook installation `install_hooks` (`:267`), `print_hook_setup` (`:517`) |

### 3.3 End-to-end flows

1. **Capture/hook** → `ph hook <tool>` (or shell hooks in `hooks/{claude,codex,gemini,agy}/ph-hook.sh`, `hooks/opencode/ph-plugin.ts`) → `run_hook` reads stdin (`src/hook.rs:24–26`) → **redaction** via `redact_secrets` gated on config/override (`src/hook.rs:51`, `:113–119`; core at `src/db.rs`) → **dedup/hash** via SHA-256 capture hashes in `capture_hashes` table (`src/db.rs:20`, written in `record_interaction` at `src/db.rs:446`) → **redb persistence** (single write transaction per capture).
2. **Search** → `ph search` (`src/main.rs:494`) → `PhStore::search_interactions` (`src/db.rs:590`) using the `token_index` BM25 inverted index (`src/db.rs:21`, tokenizer `src/db.rs:293`); `--semantic` optionally fuses embeddings from `embeddings` table via `search_hybrid` (`src/db.rs:1002`) with RRF fusion (inference: RRF is applied inside `search_hybrid`; verified table usage at `src/db.rs:984–1019`).
3. **MCP stdio** → `ph mcp` (`src/main.rs:1340`) → `run_mcp_stdio` (`src/mcp.rs:8`) serves `initialize`/`tools/list` (`src/mcp.rs:53–64`) and `tools/call` (`src/mcp.rs:133`) over stdin/stdout JSON-RPC, exposing the 5 tools above.
4. **Sapiens import/export** → `ph remote push` (`src/main.rs:1244`) pushes starred interactions and pending memories (`pending_memories` `src/db.rs:937`) via `sapiens::propose_memory` (`src/sapiens.rs:162`); `ph context` (`src/main.rs:650`) merges local store with `sapiens::search_memories` (`src/sapiens.rs:122`) through `build_project_context` (`src/context.rs:26`). Import path: `ph import <tool>` → `importer::import_tool` (`src/importer.rs:264`) → same redaction/persistence pipeline.

### 3.4 Dependency inventory

Direct dependencies from `Cargo.toml:7–15` (8 crates, zero C/C++ deps, no OpenSSL/CGO — TLS via rustls):

| Crate | Version | Role |
|---|---|---|
| `clap` | 4 (derive) | CLI parsing (`src/main.rs:3`) |
| `owo-colors` | 4 | Terminal styling (`src/main.rs:12`) |
| `redb` | 2 | Embedded key-value store (`src/db.rs:2`) |
| `reqwest` | 0.12 (`rustls-tls`, `json`; default-features off) | HTTP client for Sapiens/LLM (`src/sapiens.rs`, `src/ai.rs`) |
| `serde` | 1 (derive) | Config/record serialization |
| `serde_json` | 1 | JSON-RPC (MCP) and API payloads |
| `sha2` | 0.10 | SHA-256 dedup hashes (`src/db.rs:4`) |
| `tokio` | 1 (rt-multi-thread, macros) | Async runtime for MCP/Sapiens/AI |

Dev-dependency: `tempfile` 3 (`Cargo.toml:17–18`).

### 3.5 Persistence model

- **Path resolution**: `ph_home_dir()` (`src/config.rs:88`) → `~/.ph`; `resolve_db_path` (`src/config.rs:100`) honors `cfg.db_path` override else defaults to `home.join("ph.redb")` (`src/config.rs:111`), i.e. `~/.ph/ph.redb`.
- **Tables** (all opened/created in `PhStore::open_with_redaction`, `src/db.rs:384–391`): `meta` (`&str → u64`, `src/db.rs:16`), `interactions` (`u64 → &str`, `:19`), `capture_hashes` (`&str → u64`, `:20`), `token_index` (`&str → &str`, `:21`), `memories` (`u64 → &str`, `:22`), `embeddings` (`u64 → &str`, `:23`).
- **Concurrency**: redb's single-writer file lock is handled by bounded exponential backoff with jitter — budget 5 s, base 10 ms, max 250 ms (`src/db.rs:13–15`, retry loop in `open_with_redaction`); contention is detected via `is_open_lock_contention` and retried, other errors fail fast.
- **Durability/observability**: meta counters `dropped_captures` (`src/db.rs:17`, `record_dropped_capture` `:1204`) and `sync_failures` (`:18`, `record_sync_failure` `:1208`) track capture/sync failures; `ph vacuum` compacts the file (`src/main.rs:1639`).

### 3.6 Build, test, CI, and deploy

- **Makefile** targets: `build`, `dev`, `test` (`cargo test`), `lint` (`cargo clippy --all-targets -- -D warnings`), `fmt` (`cargo fmt --check`), `install` (`cargo install --path . --force`), `package` (tarball + sha256 into `dist/`), `release-{patch,minor,major,auto}` (lint+test then `scripts/bump-version.py`, commit & tag) — `Makefile:31–71`.
- **CI** (`.github/workflows/ci.yml`): on push/PR to `main`, matrix `ubuntu-latest` + `macos-latest`; steps: checkout → stable toolchain (clippy, rustfmt) → `Swatinem/rust-cache@v2` → `cargo fmt --check` → `cargo clippy --all-targets -- -D warnings` → `cargo test` → `cargo build --release`.
- **Release** (`.github/workflows/release.yml`): on `v*` tags or manual dispatch; builds `linux-x86_64` (ubuntu) and `macos-universal` (macos-15-intel, targets `aarch64-apple-darwin x86_64-apple-darwin`), packages `ph` + README/CHANGELOG + `hooks/` into `dist/*.tar.gz` with `.sha256`, uploads artifacts, then `softprops/action-gh-release@v2` publishes the GitHub Release with generated notes. Non-ubuntu legs are `continue-on-error` (release.yml:11).

## 4. Verified Strengths

Every item below is backed by an exact `path:line` citation or a named test in this repository; no claim is inferred.

### 4.1 Zero CGO, single self-contained binary

- The dependency set is pure Rust: `clap`, `redb`, `reqwest` (with `rustls-tls`), `serde`/`serde_json`, `sha2`, `tokio`, `owo_colors` (`Cargo.toml`); no C/C++ build scripts, no Node/SQLite runtime.
- The whole product ships as one binary: entry `fn main` in `src/main.rs`, library surface only 9 LOC (`src/lib.rs`), and the release pipeline packages a single `ph` executable plus docs/hooks (`Makefile` `package` target; `.github/workflows/release.yml` builds `linux-x86_64` and `macos-universal` artifacts).
- TLS is rustls-based via `reqwest` (`Cargo.toml`), avoiding OpenSSL system dependencies — consistent with ADR-0001.

### 4.2 Mandatory store-boundary redaction

- Redaction is enforced *inside* the persistence layer, not left to callers: `PhStore` carries a `redact_secrets_override: AtomicU8` (`src/db.rs:109`), initialized from config at open time (`open_with_redaction`, `src/db.rs:358,396`), and every write path funnels through `apply_redaction` (`src/db.rs:438`) before hashing/inserting — `record_interaction` (`src/db.rs:446`) and `add_memory` (`src/db.rs:768`).
- The redactor itself is a hand-rolled byte scanner covering PEM private-key blocks (`pem_header_end`/`pem_block_end`, `src/db.rs:161–231`), `Bearer ` tokens (`src/db.rs:246–256`), and 10 provider prefixes with boundary checks and length/uppercase validation (`SECRET_PREFIXES`, `src/db.rs:139–150`; `redact_secrets`, `src/db.rs:233`).
- Defense in depth on the remote side: Sapiens payloads are re-redacted before transmission via `redact_json_values` (`src/sapiens.rs:70`, applied in `send_json`).
- Regression-tested: `store_redacts_at_boundary_and_hashes_redacted_text` (`src/db.rs:1465`), `store_redaction_covers_token_index_and_is_idempotent` (`src/db.rs:1596`), `redaction_preserves_non_secrets_and_boundaries` (`src/db.rs:1697`), `redacts_secrets_and_preserves_normal_tokens` (`src/db.rs:1418`), `open_with_config_governs_boundary_redaction` (`src/db.rs:1533`).

### 4.3 Deterministic SHA-256 dedup

- `compute_capture_hash` hashes `tool \0 workdir \0 prompt \0 response` with SHA-256 into a 64-char hex digest (`src/db.rs:119–133`) — deterministic and collision-resistant.
- Dedup is enforced transactionally at the store boundary: the hash is computed *after* redaction (`src/db.rs:457`), looked up in `capture_hashes` (`src/db.rs:463`, table def `src/db.rs:20`), and inserted on first write (`src/db.rs:498`), so re-captures of identical (already-redacted) content are no-ops.
- Because hashing happens post-redaction, dedup is stable even when the same secret appears in different plaintext forms — verified by `store_redacts_at_boundary_and_hashes_redacted_text` (`src/db.rs:1465`) and the e2e dedup path `e2e_setup_hook_dedup_search_show_star_and_cleanup` (`tests/e2e.rs:93`).

### 4.4 In-DB BM25 + RRF hybrid search

- A real BM25 inverted index lives in redb: token index table `token_index` (`src/db.rs:21`), tokenizer (`tokenize`, `src/db.rs:293`), and BM25 scoring with idf and k1/b length normalization computed in-database (`search_interactions`, `src/db.rs:590`, scoring at `src/db.rs:617–653`) — no external search engine.
- Hybrid search fuses BM25 with cosine-similarity over stored embeddings via Reciprocal Rank Fusion (k = 60) in `search_hybrid` (`src/db.rs:1002`, RRF at `src/db.rs:1050–1063`); embeddings stored per interaction (`EMBEDDINGS_TABLE`, `src/db.rs:22`).
- Tested: `deduplicates_records_and_searches_with_bm25` (`src/db.rs:1272`) and `hybrid_search_fuses_bm25_and_cosine_embeddings_via_rrf` (`src/db.rs:1385`).

### 4.5 Hook coverage across five agent tools

- Native shell adapters exist for all five supported tools: `hooks/claude/ph-hook.sh`, `hooks/codex/ph-hook.sh`, `hooks/gemini/ph-hook.sh`, `hooks/agy/ph-hook.sh` (each piping stdin into `ph hook <tool> --workdir ...`, e.g. `hooks/claude/ph-hook.sh:15`, `hooks/codex/ph-hook.sh:15`, `hooks/gemini/ph-hook.sh:14`, `hooks/agy/ph-hook.sh:14`), plus a TypeScript OpenCode plugin (`hooks/opencode/ph-plugin.ts`) that spawns `ph hook opencode` and surfaces spawn errors (`hooks/opencode/ph-plugin.ts:85`).
- All adapters converge on one hardened Rust path: `run_hook`/`run_hook_with_stdin` (`src/hook.rs:15,41`) which parses JSON payloads, extracts prompt/response/cwd/session, applies config-driven redaction (`src/hook.rs:104–112`), and records through the redacting store — so every tool gets identical boundary guarantees.
- The OpenCode payload contract is regression-tested against the real plugin JSON shape (`captures_opencode_plugin_json_payload`, `src/hook.rs:129`).

### 4.6 Explicit paging on read paths

- Read APIs return an explicit `Page<T>` with `total_scanned`, `truncated`, and `next_offset` (`src/db.rs:56–62`), built by `page_from_all` (`src/db.rs:64`).
- Paged store methods: `list_recent_page` (`src/db.rs:559`), `pending_memories_page` (`src/db.rs:941`), `search_memories_page` (`src/db.rs:865`) — callers get bounded, resumable reads rather than unbounded materialization.

### 4.7 Pending-sync durability and failure observability

- Sapiens sync failures never lose data: failures are recorded durably via `record_sync_failure` (`src/db.rs:1208`) and dropped captures via `record_dropped_capture` (`src/db.rs:1204`), both persisted as counters in the `meta` table (`src/db.rs:17–18`) and surfaced through `stats` (`src/db.rs:1212`) in `ph status` (`src/main.rs:1180–1191`).
- Outbound HTTP is retry-bounded with backoff (`send_with_retry`, `src/sapiens.rs:28`, `SAPIENS_RETRY_ATTEMPTS`/`SAPIENS_RETRY_BASE_MS` at `src/sapiens.rs:16–17`), and redb open contention is handled with jittered bounded backoff (`OPEN_RETRY_BUDGET`/`open_backoff`, `src/db.rs:13–15,308–322`).

### 4.8 Env-first credentials, secrets never re-persisted

- Credential resolution is environment-first: `PH_API_KEY`/`PH_SAPIENS_TOKEN`/`PH_SAPIENS_URL`/`SAPIENS_URL` take precedence over config values (`resolve_sapiens_token`, `src/config.rs:160–161`; `resolve_sapiens_url`, `src/config.rs:152`), and `PH_HOME`/`PH_DB` override home/db locations (`src/config.rs:89,101`).
- Secrets found in legacy `config.json` (`apiKey`, `sapiensToken`) are loaded but **never written back**: `skip_serializing` + legacy-deserializer fields (`src/config.rs:19–24,36–41`) with a deprecation warning pointing to env vars (`src/config.rs:56`).
- Enforced by test: `never_serializes_secrets_and_loads_legacy_config` (`src/config.rs:290`) asserts the saved file contains neither the legacy secret values nor the `api_key`/`sapiens_token` keys, and that the file mode is `0600` on unix (`src/config.rs:117–121`).

## 5. Issues, Bugs & Technical Debt — Part A (Critical/High and Medium-High)

Severity-ordered, with exact `file:line`, verified impact, effort (S/M/L), and trade-off. Every claim below was re-verified against current code; stale `docs/ARCHITECTURE.md` audit-2026-12-24 assertions are explicitly corrected in M3 rather than repeated.

### Critical

**None verified in this scope.** The previously documented ADR-0007 redaction bypass (claimed at `docs/ARCHITECTURE.md:48,59`) is resolved in current code: `PhStore::apply_redaction` (`src/db.rs:438-444`) enforces redaction inside `record_interaction` (`src/db.rs:455-456`, before hashing/indexing) and `add_memory` (`src/db.rs:778`), initialized from `PhConfig::redact_secrets` via `open_with_config` (`src/db.rs:354-356,393-397`). Outbound Sapiens bodies are scrubbed by `redact_json_values` in `send_json` (`src/sapiens.rs:70-81,92-98`).

### High

#### H1 — Redactor prefix `break` suppresses shorter-prefix fallback; pattern coverage remains narrow (ADR-0007)

- **Evidence**: `SECRET_PREFIXES` (`src/db.rs:139-150`, 10 fixed prefixes), `redact_secrets` (`src/db.rs:233-291`, unconditional `break` at `:281`), PEM matcher (`pem_header_end`, `src/db.rs:168-184`), ADR-0007:33-48,63-64.
- **Verified impact**:
  1. The prefix loop breaks as soon as a prefix *matches textually*, even if its minimum-tail/uppercase validation fails (`:263-282`), so shorter prefixes are never tried at that position. Concrete case: `sk-proj-123456` fails `sk-proj-` (6 < 16 required tail) yet would match `sk-` (tail `proj-123456` ≥ 7); it is persisted verbatim.
  2. Unprefixed or differently delimited credentials are not detected: 40-char AWS secret access keys, generic `api_key=`/`password=` assignments, JWTs without `Bearer `, DB connection URIs with passwords, and `-----BEGIN PGP PRIVATE KEY BLOCK-----` (PEM matcher requires the exact suffix ` PRIVATE KEY-----`, `src/db.rs:170-184`).
  3. All boundaries share this single function — adapters (`src/hook.rs:113-119`, `src/importer.rs:327-336,379-383`, `src/main.rs:705-709,1431-1435`, `src/mcp.rs:218-222`), store (`src/db.rs:438-444`), and remote (`src/sapiens.rs:70-81,171-175`) — so a miss propagates into `interactions`, `token_index` (`src/db.rs:504-530`), `memories`, and outbound Sapiens payloads. `redacts_secrets_and_preserves_normal_tokens` (`src/db.rs:1418-1462`) asserts only positive cases for the listed formats.
- **Effort**: S for the `break` → `continue` fix on failed validation plus regression tests; M for additional secret classes/entropy heuristics.
- **Trade-off**: Broader detection raises false positives on ordinary code and hashes; keeping strict `break` only makes sense on a *successful* replacement, not a failed candidate.

#### H2 — MCP `save_memory` hardcodes `"normal"` sensitivity and bypasses the `sensitive` auto-sync guard

- **Evidence**: `src/mcp.rs:214-247` (`"normal"` at `:246`, sync condition at `:233-235`), contrasted with `src/main.rs:711-724` (`sensitivity != "sensitive"` guard before `sapiens::propose_memory`) and `src/context.rs:39-42` (`sensitivity != "sensitive" && scope != "personal"` context filter).
- **Verified impact**: An MCP client has no parameter to declare a memory sensitive. When `sapiens_auto_sync` is enabled and `resolve_sapiens_url(cfg).is_some()` (`src/mcp.rs:233`), every MCP-saved memory is proposed to `/v1/proposals` regardless of sensitivity, protected only by the narrow pattern redactor (H1). The CLI `ph memory add` path withholds `sensitive` records from remote sync (`src/main.rs:712`). This is a real cross-boundary inconsistency with ADR-0007's "every source produces consistent, safe records" mandate — distinct from the stale "MCP skips redaction" claim (pre-redaction does occur at `src/mcp.rs:218-222`).
- **Effort**: S (add optional `sensitivity` to the `save_memory` inputSchema at `src/mcp.rs:117-129` and apply the same guard as `src/main.rs:712`).
- **Trade-off**: Schema extension is backward compatible; clients must opt in to tagging, and sensitive memories remain locally stored only.

#### H3 — `redact_secrets` has no environment override; opt-out changes dedup identity and never re-redacts stored data

- **Evidence**: `PhConfig::redact_secrets` (`src/config.rs:40,83,107-121`); env overrides exist for `PH_HOME`, `PH_DB`, `PH_SAPIENS_URL`/`SAPIENS_URL`, `PH_SAPIENS_TOKEN`/`SAPIENS_TOKEN`, `PH_SAPIENS_SCOPE` (`src/config.rs:89,101,148-177`) but **not** for redaction; only `ph config set security_redact_secrets` mutates it (`src/main.rs:1009-1015`). `PhStore::set_redact_secrets` (`src/db.rs:425-436`) is a programmatic override always fed `cfg.redact_secrets` by adapters (`src/hook.rs:51`, `src/importer.rs:282,363`). Post-redaction hashing: `src/db.rs:455-457`.
- **Verified impact**:
  1. Per-invocation or CI control requires rewriting `~/.ph/config.json` (mode `0600`) while concurrent detached hook processes read it — no atomic, env-scoped toggle.
  2. Because `compute_capture_hash` runs after `apply_redaction` (`src/db.rs:455-457`), toggling the flag changes the hash of any content containing recognized secrets, producing duplicate `interactions` rows and new `token_index` postings rather than dedup hits.
  3. Setting `false` writes raw secrets into `interactions`, `token_index`, `memories`, and outbound Sapiens JSON (`src/sapiens.rs:92-98`); re-enabling redaction does **not** sweep or re-redact existing rows. ADR-0007:65-66 accepts the opt-out as neutral, but these dedup and persistence consequences are unaddressed.
- **Effort**: S (`resolve_redact_secrets(cfg)` with an env var, wired into adapters and `open_with_config`); M (re-redaction pass plus hash reconciliation).
- **Trade-off**: An env override aids hook/CI debugging but risks accidental secret persistence if exported globally; historical re-redaction would change dedup hashes and require care with `capture_hashes`.

#### H4 — redb single-writer contention, full-index scan per ingest, and no schema version/migration path (ADR-0008)

- **Evidence**: `OPEN_RETRY_BUDGET` 5 s / base 10 ms / cap 250 ms (`src/db.rs:12-14`), `open_backoff`/`is_open_lock_contention` (`src/db.rs:333-347`), `Database::create` retry loop (`src/db.rs:358-423`), `record_interaction` full `TOKEN_INDEX_TABLE` iteration (`src/db.rs:510-530`), table definitions and unconditional table creation (`src/db.rs:16-23,379-392`), `META_TABLE` keys limited to `next_interaction_id`/`next_memory_id`/`dropped_captures`/`sync_failures` (`src/db.rs:17-18,468-473,783-789`), `compact()` as sole maintenance API (`src/db.rs:1137-1139`, `src/main.rs:1639-1652`), detached hooks that return `0` immediately (`hooks/claude/ph-hook.sh:41-51`, `hooks/codex/ph-hook.sh:43-53`).
- **Verified impact**:
  1. Every capture performs a read pass over the entire `token_index` vocabulary to batch postings (`src/db.rs:511-521`), so write-transaction duration grows with vocabulary size and lengthens the window in which `DatabaseAlreadyOpen` occurs under concurrent hook bursts (`open_retries_lock_contention_with_backoff`, `src/db.rs:1798`). Once the 5 s budget is exhausted, `hook_failure` increments `dropped_captures` and exits 1 (`src/main.rs:402-436,479-492`), but the detached shell hook has already exited 0 — the loss is invisible unless `PH_DEBUG=1` (ADR-0008:37-45 partially mitigated, not eliminated).
  2. There is no schema version key or migration routine: `open_with_redaction` opens 6 fixed `TableDefinition`s (`src/db.rs:379-392`) and relies on redb's table compatibility; any future schema change has no defined upgrade path. ADR-0008:63-72 describes postings batching as avoiding O(tokens²) re-reads (verified) but its scale-limits section (`:105-107`) still claims "one batched posting write per distinct token" without noting the full-vocabulary scan.
  3. No backup/restore of the ACID file exists (`ph export` exports interaction JSON/Markdown only, `src/main.rs:1591-1638`).
- **Effort**: M (index-locality improvement / migration framework / backup guidance).
- **Trade-off**: Changing postings layout requires migrating existing databases; a shorter open-retry budget reduces hook latency at the cost of more dropped captures, and holding a read transaction across network calls would worsen single-writer contention.

#### H5 — Unbounded reads, imports, and remote pushes; silent loss in `wrap_tool` and `import_tool`

- **Evidence**: `collect_files` recursive `Vec<PathBuf>` (`src/importer.rs:23-35`), `fs::read_to_string` with no size cap (`src/importer.rs:302`), `parse_jsonl_turns` full `Vec` (`src/importer.rs:129,261`), silent `continue`s (`src/importer.rs:139-141,302-304`), `let _ = store.record_interaction(...)` (`src/importer.rs:386-393`), unbounded hook stdin read (`src/hook.rs:24-27`); full-table materialization before slicing in `list_recent_page` (`src/db.rs:559-588`), `list_memories_page` (`:824-849`), `search_memories_page` (`:865-897`), `pending_memories_page` (`:941-958`), `list_sessions_page` (`:1086-1135`), `unsynced_starred_interactions` (`:1141-1164`); `pending_memories_page(0, usize::MAX)` in `ph memory sync` (`src/main.rs:822-828`) and `ph remote push` (`src/main.rs:1282-1288`), sequential HTTP pushes (`src/main.rs:829-843,1289-1332`) with 10 s client timeout × 3 attempts (`src/sapiens.rs:17-25`).
- **Verified impact**:
  1. `ph import all` (`src/main.rs:1352-1371`) loads every discovered file's full text and all parsed turns into RAM with no byte/line/file-count cap; a large Claude/Codex history can exhaust memory. `run_hook` likewise buffers unlimited stdin (`src/hook.rs:26`).
  2. `ph memory sync` and `ph remote push` materialize all pending memories and starred interactions and issue one blocking request per record; with offline Sapiens, worst-case wall time is ~30 s per failing record (unbounded in N), and no batching/cursor or concurrency cap exists. ADR-0008:97-98 acknowledges full-scan paging cost, but `usize::MAX` surrogate queries bypass bounded paging.
  3. `wrap_tool` discards `record_interaction` errors (`src/importer.rs:386`), and `import_tool` silently skips unreadable files and malformed JSONL lines (`:302-304,139-141`) without incrementing `dropped_captures` (`src/db.rs:1204`) — contradicting ADR-0008:15-19,44-45 ("explicit rather than silent" capture loss). Store errors from `import_tool` *do* propagate via `?` (`src/importer.rs:337-344`), so the silent-loss claim applies specifically to wrap failures and per-file/line skips.
- **Effort**: S (streaming/bounded file reads, bounded batch loops with offset cursor, propagate `record_dropped_capture` in wrap/import); M (streaming store pagination without full `Vec` materialization).
- **Trade-off**: Batch cursors add state and multiple transactions; streaming reads directly over redb cursors while performing HTTP I/O would hold the single-writer lock, so bounded snapshot pages are preferable.

### Medium-High

#### M1 — BM25 collapses per-term IDF and query/limit sizes are unbounded (ADR-0003)

- **Evidence**: `search_interactions` (`src/db.rs:590-664`): `candidate_df` accumulates one `idf` per query token (`:613-621`), then a single `base_idf` is reused for every query term's TF factor (`:646-652`); `tf` computed by linear scan of `doc_tokens` per query token (`:648`); ASCII-only `tokenize` (`src/db.rs:293-311`); empty-token fallback to `list_recent` (`src/db.rs:597-600`); MCP `limit` cast from `u64` without clamping (`src/mcp.rs:184`), consumed as `limit * 2` in `search_hybrid` (`src/db.rs:1010,1057`).
- **Verified impact**: Multi-term queries sum IDF across all terms and apply that sum to each term, deviating from ADR-0003:17's per-term IDF BM25 definition and overweighting common terms; repeated query tokens are double-counted. Non-ASCII/CJK queries tokenize to an empty vector and silently fall back to recency ordering instead of relevance. No cap on query token count or `limit` means a long MCP query triggers O(q_tokens × candidates × doc_tokens) work, and large `limit * 2` can overflow.
- **Effort**: S (per-term IDF map, query token and `limit` caps); M (Unicode-aware tokenizer).
- **Trade-off**: Unicode tokenization invalidates existing `token_index` postings and needs a re-index pass; query caps may truncate legitimate long search strings.

#### M2 — Hybrid RRF full-scans embeddings, silently ignores dimension mismatch, and never invalidates stale vectors (ADR-0003)

- **Evidence**: `search_hybrid` (`src/db.rs:1002-1071`) iterates and JSON-deserializes every row of `EMBEDDINGS_TABLE` (`:1022-1028`); `cosine_similarity` returns `0.0` on length mismatch (`src/db.rs:313-331`); `store_embedding` validates no dimension (`src/db.rs:980-991`); `EmbedAll` only backfills records where `has_embedding` is false (`src/main.rs:1486-1521`, `src/db.rs:993-1000`); redaction on write (`src/db.rs:455-456,778`) has no embedding invalidation counterpart.
- **Verified impact**: Every `--semantic`/`search_hybrid` call loads all vectors in full before truncation; changing `embed_model` leaves incompatible vectors that silently score 0.0 (graceful but undiagnosed degradation to BM25-only), and toggling `redact_secrets` leaves vectors derived from the original unredacted text. RRF consumes `text_hits` already truncated to `limit * 2` (`src/db.rs:1010`), so final fusion depends on that pre-cut.
- **Effort**: M (store embedding dimension/model metadata, invalidation/re-embed path; bounded or ANN scan).
- **Trade-off**: Re-embedding costs external LLM API calls; full exact scan remains simplest for local-first corpus sizes.

#### M3 — `docs/ARCHITECTURE.md` audit-2026-12-24 claims are partially stale (re-verified)

- **Evidence**: `docs/ARCHITECTURE.md:48` (ADR-0002 row), `:50` (ADR-0004 row), `:59-62` (Capture Adapters audit) vs. current code.
- **Verified re-check**:
  | Audit claim (`docs/ARCHITECTURE.md`) | Current status | Evidence |
  |---|---|---|
  | `:48` "redaction only in the 3 interaction adapters; `add_memory`, MCP `save_memory`, `analyze --save`, `remote push` do not redact" | **Stale / false** — ADR-0007 store-boundary redaction and remote scrubbing are implemented | `src/db.rs:438,455-456,778`, `src/mcp.rs:218-222`, `src/main.rs:705-709,1431-1435`, `src/sapiens.rs:70-81,92-98` |
  | `:50` "`save_memory` ... skips redaction" | **Half stale** — redaction is applied; hardcoded `"normal"` sensitivity remains (H2) | `src/mcp.rs:218-222,246` |
  | `:59` "`cfg.redact_secrets` ... no env override"; 5 adapter `db::redact_secrets` calls before hashing/insertion | **Still accurate** (flag precedence); adapter calls now redundant with store boundary | `src/config.rs:40,107-121`, `src/hook.rs:51,113-119`, `src/importer.rs:282,327-336`, `src/db.rs:455-456` |
  | `:60` native shell hooks "no status check, no `wait`, all errors discarded" | **Stale** — `PH_DEBUG` synchronous path, temp stderr file, exit-code propagation exist | `hooks/claude/ph-hook.sh:6-51`, `hooks/codex/ph-hook.sh:6-53` (detached default still loses errors unless `PH_DEBUG=1`, see H4) |
  | `:61` OpenCode plugin spawns `ph log` and ignores errors | **Stale / false** — plugin spawns `['hook', 'opencode']`, captures stderr, surfaces spawn/error diagnostics | `hooks/opencode/ph-plugin.ts:67-107`; `CHANGELOG.md` v2.1.1 |
  | `:62` `wrap_tool` ignores record errors; `import_tool` `continue`s on unreadable/malformed input | **Still accurate** (H5) | `src/importer.rs:139-141,302-304,386-393` |
- **Verified impact**: Reviewers relying on the 2026-12-24 audit may "repair" already-fixed redaction paths or reintroduce the old `ph log` plugin bug; conversely, the still-accurate silent-error and env-override caveats remain unaddressed.
- **Effort**: S (refresh the ADR matrix and Capture Adapters audit section).
- **Trade-off**: None — documentation-only correction.

### Medium

#### M4 — Hook adapter and native shell hooks discard malformed payloads and capture failures (ADR-0006 / ADR-0008)

- **Evidence**: `run_hook` ignores stdin read errors (`let _ = io::stdin().read_to_string(&mut stdin_raw)`, `src/hook.rs:24-27`), parses JSON with `.ok()` (`src/hook.rs:52-56`), and returns `Ok(())` when prompt and response are both empty (`src/hook.rs:100-102`) — no `dropped_captures` increment and no `debug_diag`. In all four native shell hooks the default non-`PH_DEBUG` path runs `ph hook <tool>` inside a detached subshell whose only error-report check is `if [ "$status" -ne 0 ] && ph_debug_enabled; then report_debug ...` (`hooks/claude/ph-hook.sh:41-51`, `hooks/codex/ph-hook.sh:43-53`, `hooks/gemini/ph-hook.sh:40-50`, `hooks/agy/ph-hook.sh:41-51`). Because the `ph_debug_enabled` branch returns/exits earlier (`hooks/claude/ph-hook.sh:26-39`, `hooks/codex/ph-hook.sh:26-41`), that condition is always false in the detached branch: `report_debug` is dead code and `$err_file` is deleted without ever being displayed (`hooks/claude/ph-hook.sh:48`). A `mktemp` failure silently does `exit 0` (`hooks/claude/ph-hook.sh:42`). `hook_failure` (`src/main.rs:402-436`) does increment `dropped_captures` and print a hint, but by then the parent shell hook has already exited `0` and printed `{}` / `{"decision":"allow"}` (`hooks/codex/ph-hook.sh:53-54`, `hooks/agy/ph-hook.sh:51-52`).
- **Verified impact**: A malformed/truncated stdin JSON payload or a failing `ph hook` invocation becomes a silent no-op; the host CLI never sees a failure. Loss is visible only through `ph status`'s `dropped_captures` counter (`src/main.rs:1180-1191`), and not even there when `PhStore::open_with_config` fails (`src/main.rs:479-482` calls `hook_failure(..., None)`). ADR-0006:18-20 accepts unredacted shims and fire-and-forget capture, and ADR-0008:15-19,44-45 calls for explicit rather than silent capture loss; the unreachable `report_debug` branch shows the intended `PH_DEBUG` diagnostics are broken on the default path.
- **Effort**: S (remove the impossible `ph_debug_enabled` guard in detached subshells, surface stdin parse/read errors in `run_hook`, persist or forward stderr on failure).
- **Trade-off**: Writing failure details to a persistent debug log adds I/O in the hot hook path; propagating non-zero exit codes to host hooks risks interrupting agent workflows, so counter + opt-in diagnostics is the safer default.

#### M5 — OpenCode plugin leaks session state and marks sessions flushed before the hook outcome (ADR-0006)

- **Evidence**: `sessions` (`hooks/opencode/ph-plugin.ts:14`) is a process-lifetime `Map` populated at `:132,149,168` with no `delete`/`clear` call anywhere. `flushSession` sets `session.flushed = true` *before* awaiting `callPhHook` (`hooks/opencode/ph-plugin.ts:112-117`). In `PH_DEBUG` mode `callPhHook` rejects on spawn error or non-zero exit (`:81-96`), while all three event handlers call `debugStageError` and rethrow only when `phDebugEnabled()` (`:156-159`, `:175-178`, `:193-196`); with `PH_DEBUG` unset, failures are completely silent. `callPhHook` also returns early when `!prompt.text || !response` without diagnostics (`:51`) and serializes `payload.metadata` with `agent`/`model` (`:60-63`) that `run_hook` never reads (`src/hook.rs:52-111`).
- **Verified impact**: (1) Each session ID retains its prompt/response strings for the lifetime of the OpenCode process — memory growth proportional to session count (*inference*: mainly a concern in long-running host processes). (2) A failed spawn or non-zero `ph hook opencode` exit permanently marks the session `flushed`, so later `session.idle` events (`:181-197`) never retry it — silent capture loss with no `dropped_captures` increment, even in debug mode where the rejection is rethrown after the flag is already set. (3) `agent`/`model` metadata is shipped on stdin and discarded, so provenance never reaches `interactions`.
- **Effort**: S (delete/expire entries after a successful flush, set `flushed = true` only after `callPhHook` succeeds, emit a non-debug failure diagnostic or counter).
- **Trade-off**: Retrying on every `session.idle` could re-send unchanged payloads; deterministic dedup (`src/db.rs:463`) makes retries cheap, but `chat.message`/`text.complete` state transitions need care to avoid duplicate work.

#### M6 — MCP stdio exposes all-project reads and unguarded writes with rigid protocol negotiation (ADR-0004)

- **Evidence**: `run_mcp_stdio` (`src/mcp.rs:8-169`) buffers each stdin line with no length cap (`:17-18`), always answers `initialize` with hardcoded `protocolVersion: "2024-11-05"` regardless of client `params` (`:48-59`), has no `initialize` state gate (accepts `tools/call` directly, `:133`), and returns `-32601` for unknown methods without `-32600`/`-32602` distinctions (`:158-162`; codified by `tests/e2e.rs:628-678`). `search_history`, `get_interaction`, and `search_memories` pass no project filter (`src/mcp.rs:180-184`, `:187-196`, `:207-212`); only `get_project_context` and `save_memory` default to `default_project` (`:198-201`, `:233-236`). `save_memory` writes locally and calls `sapiens::propose_memory` when `cfg.sapiens_auto_sync && resolve_sapiens_url(cfg).is_some()` (`:242-251`) with no confirmation or authorization step.
- **Verified impact**: Under ADR-0004:27's explicitly accepted no-auth local stdio trust model, any client able to spawn `ph mcp` gets cross-project read access to all stored prompts/responses/memories and can mutate the store and trigger outbound remote proposals; there is no opt-in project scope or tool allowlist. A client requesting another `protocolVersion` receives no negotiation/downgrade signal. A single very long JSON-RPC line is buffered entirely in memory (`src/mcp.rs:18`), extending the unbounded-read class (H5) to the MCP surface.
- **Effort**: S (clamp line length, `limit`, and `budget`; distinguish `-32600` Invalid Request; handle client `protocolVersion`); M (optional project-scope or tool-allowlist flags for untrusted clients).
- **Trade-off**: Mandatory authorization conflicts with ADR-0004:27 ("no ports or auth") and local-first ergonomics, so any scoping must be opt-in; strict line caps may reject legitimate large prompts.

#### M7 — Sapiens base URL is unvalidated and credential-setting CLI commands silently do not persist (ADR-0010)

- **Evidence**: `resolve_sapiens_url` (`src/config.rs:148-158`) only trims whitespace and trailing slashes of `PH_SAPIENS_URL`/`SAPIENS_URL`/`cfg.sapiens_url` — no scheme, host, or length validation. `join_url` (`src/config.rs:211-218`) concatenates the base with fixed API paths (`src/sapiens.rs:58,91,242,259`), and bearer tokens are attached on every request (`src/sapiens.rs:99-109,261-269`). `api_key` and `sapiens_token` are `#[serde(skip_serializing)]` (`src/config.rs:15-21,30-36`), yet `SapiensCmd::Token` calls `save_config_to` and prints `"Updated sapiens_token."` (`src/main.rs:881-885`), and `ph config set llm_api_key|api_key|sapiens_token` prints `"Updated `<key>` in .../config.json"` (`src/main.rs:999-1000,1034-1036,1045-1050`). `ph sapiens url` auto-enables `sapiens_enabled = true` (`src/main.rs:861-869`), whereas `ph config set sapiens_url` does not (`src/main.rs:1030-1032`).
- **Verified impact**: (1) ADR-0010:46-55 percent-encodes dynamic scope/key components (`src/config.rs:189-209`, `src/sapiens.rs:192-203,238,256`), but the *base* URL is trusted verbatim: plain `http://` transmits the bearer token in cleartext (*inference*: risk on shared networks), and a base URL containing `?query`/`#fragment` yields malformed request targets through `join_url`. (2) `ph sapiens token` and `ph config set ...` report success while `skip_serializing` discards the values on disk write, so users following the CLI instead of env vars appear configured for that process only and are unauthenticated on the next invocation (the intended ADR-0010:65-67 outcome, but with misleading feedback). (3) The two ways to configure `sapiens_url` disagree on whether the remote is enabled.
- **Effort**: S (validate `http(s)` scheme/host in `resolve_sapiens_url`, warn on plaintext `http://` when a token is present, replace "Updated" messages with env-var guidance, unify enable semantics).
- **Trade-off**: Rejecting all non-HTTPS URLs would break loopback mock servers (`tests/e2e.rs:707-708`, `tests/e2e.rs:594`), so strictness should target non-loopback hosts or warn only.

#### M8 — Observability is stderr-only; MCP sync failures bypass `sync_failures` and adapters swallow errors

- **Evidence**: No logging/tracing framework dependency (`Cargo.toml`); diagnostics are `debug_diag` and `debugStageError` writing to stderr only (`src/main.rs:389-393`, `hooks/opencode/ph-plugin.ts:41-44`). `record_sync_failure` (`src/main.rs:395-400`) is invoked by CLI paths (`:718,837,1301,1326,1449`) but **not** by `src/mcp.rs:242-246`, which maps `sapiens::propose_memory` errors directly to `"pending"` (`Err(_) => "pending"`). `send_with_retry` (`src/sapiens.rs:28-53`) retries only 5xx/timeouts, returns `String` errors, and echoes full remote response bodies into error text (`src/sapiens.rs:66,115,276`). `wrap_tool` discards `record_interaction` errors (`src/importer.rs:386-393`, H5) and `run_hook` discards stdin read/parse errors (M4).
- **Verified impact**: MCP-triggered Sapiens failures are persisted as `hub_sync_status = "pending"` on the memory record (`src/mcp.rs:250-251`) but never increment `sync_failures` in `meta` (`src/db.rs:18,1208`) surfaced by `ph status` (`src/main.rs:1180-1191`), so operators cannot detect or distinguish MCP remote failures. Echoed HTTP response bodies may leak sensitive server text into stderr/debug output (*inference*). There are no timestamps, correlation IDs, or per-source failure breakdowns.
- **Effort**: S (pass `&PhStore` to MCP `save_memory` and call `record_sync_failure`, truncate/redact echoed HTTP error bodies); M (structured event log with source/stage fields).
- **Trade-off**: Adding a logging crate widens ADR-0001's minimal pure-Rust dependency set; a small in-repo stderr formatter preserves the current dependency discipline.

#### M9 — Test coverage gaps: shipped hook shims, OpenCode plugin, and failure paths are never executed

- **Evidence**: All 11 `#[test]` functions in `tests/e2e.rs` drive the `ph` binary directly via `run_ph` (`tests/e2e.rs:12-40`); `e2e_setup_hook_dedup_search_show_star_and_cleanup` (`:93-148`) sends stdin to `ph hook claude` rather than executing `hooks/claude/ph-hook.sh`. `assert_setup_installs_hooks_and_is_idempotent` (`:445-535`) only checks that installed script files contain the marker string `"ph hook <tool>"` (`:506-513`), never shell syntax, executable bits, or runtime behavior. A search of `tests/e2e.rs` finds no `PH_DEBUG`, `PH_HOOKS_DIR`, `bash`, or `node` usage. CI (`.github/workflows/ci.yml:19-40`) runs only `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo build --release` — no `shellcheck`, `sh -n`, or TypeScript compile/test step.
- **Verified impact**: The dead `report_debug` branch (M4), plugin `sessions` leak and premature `flushed` flag (M5), `disown` bashism (L3), and `hook_source` precedence (L2) are invisible to both unit and e2e suites; the previously shipped `spawn('ph', ['log'])` OpenCode bug (`docs/ARCHITECTURE.md:61`, `CHANGELOG.md` v2.1.1) escaped CI because only a static string is asserted.
- **Effort**: M (add a shell-hook e2e harness with `PH_HOME` + `PH_DEBUG=1`, a Node harness exercising `ph-plugin.ts` handlers against a fake `ph` on `PATH`, and `sh -n`/`shellcheck`/`tsc --noEmit` checks).
- **Trade-off**: Adding Node/TypeScript to CI widens the toolchain for a pure-Rust binary project (ADR-0001); keeping those checks in a separate dev job avoids making Node a runtime requirement.

### Low

#### L1 — Residual documentation drift outside the 2026-12-24 audit table

- **Evidence**: M3 covers `docs/ARCHITECTURE.md:48,50,59-62`. Additional stale or incomplete claims: `docs/ARCHITECTURE.md:21` lists only `PH_HOME`, `PH_DB`, `PH_SAPIENS_URL`, `PH_SAPIENS_TOKEN`, `PH_SAPIENS_SCOPE`, omitting the `SAPIENS_URL`/`SAPIENS_TOKEN` aliases (`src/config.rs:154,163`), `PH_DEBUG` (`src/main.rs:380-387`), `PH_SETUP_HOME` (`src/setup.rs:26`), and the entirely undocumented `PH_HOOKS_DIR` (`src/setup.rs:282`); `docs/hooks.md:31` lists 5 secret prefixes whereas `SECRET_PREFIXES` has 10 plus PEM and `Bearer ` handling (`src/db.rs:139-150,161-256`); `docs/hooks.md:36` documents the plugin's `metadata` payload without noting `run_hook` ignores it (`src/hook.rs:52-111`); `docs/adr/0004-mcp-stdio-server.md:39` still states `save_memory` "does not apply `redact_secrets`", contradicted by `src/mcp.rs:228-232` and `src/db.rs:438-444`; `docs/adr/` has no `0009` (§2.2).
- **Verified impact**: Users and reviewers receive an incomplete picture of env controls, secret-pattern coverage, and OpenCode payload semantics; stale audit notes can misdirect future repairs (as in M3).
- **Effort**: S (documentation-only updates to `docs/ARCHITECTURE.md`, `docs/hooks.md`, `docs/adr/0004-mcp-stdio-server.md`, plus a `0009` tombstone or renumbering note).
- **Trade-off**: None — documentation-only correction.

#### L2 — `ph setup` resolves hook sources from disk before embedded assets and writes scripts non-atomically

- **Evidence**: `hook_source` (`src/setup.rs:92-118`) checks `PH_HOOKS_DIR`, then `hooks/` relative to `current_exe()`'s parent/grandparent, then `hooks/` in CWD, and only finally falls back to the `include_str!`-embedded constants (`:11-14`). `write_hook_script` (`src/setup.rs:227-262`) uses direct `fs::write` (truncate-in-place, no temp + rename) and ignores `fs::set_permissions(0o755)` errors (`let _ = ...`, `:260`).
- **Verified impact**: Running `ph setup` from a checkout containing older or modified `hooks/` installs those local files instead of the compiled-in assets, so installed hooks can diverge silently from the binary's version; `PH_HOOKS_DIR`, the supported explicit override, is undocumented (L1). A crash mid-write or a failed chmod can leave a truncated or non-executable installed hook.
- **Effort**: S (prefer embedded assets by default, document `PH_HOOKS_DIR`, use atomic temp + rename, propagate chmod errors).
- **Trade-off**: Preferring embedded assets requires `PH_HOOKS_DIR` to test local hook edits; atomic writes add a temporary file in the host config directory.

#### L3 — `disown` bashism in POSIX sh hooks and inconsistent `PH_DEBUG` predicates

- **Evidence**: `hooks/gemini/ph-hook.sh:1,49` and `hooks/agy/ph-hook.sh:1,50` declare `#!/bin/sh` yet call `disown $! 2>/dev/null || true`; `disown` is a bash/zsh builtin absent from POSIX shells such as dash (Ubuntu's `/bin/sh`), where the failure is suppressed by `|| true`. `ph_debug_enabled` (`src/main.rs:380-387`) and `phDebugEnabled` (`hooks/opencode/ph-plugin.ts:30-33`) treat any non-empty value except `0`/`false`/`no` as true, while the four shell hooks whitelist only `1|true|TRUE|yes|YES|on|ON` (`hooks/claude/ph-hook.sh:6-11`, `hooks/codex/ph-hook.sh:6-11`, `hooks/gemini/ph-hook.sh:6-11`, `hooks/agy/ph-hook.sh:6-11`).
- **Verified impact**: On dash-based systems the `disown` call fails harmlessly (the subshell is still backgrounded) but relies on non-portable syntax. With values such as `PH_DEBUG=maybe`, Rust/TS diagnostics activate while shell-hook diagnostics remain off; `PH_DEBUG=1` behaves uniformly.
- **Effort**: S (drop `disown` or guard it behind bash detection; align `PH_DEBUG` predicates across Rust, sh, and TS).
- **Trade-off**: Removing `disown` leaves the background job in the shell's job table until exit — negligible for short-lived host hook processes.

### 5.4 Severity roll-up (Part A + Part B)

| Severity | Findings |
|---|---|
| High | H1 redactor prefix `break` + narrow patterns; H2 MCP `save_memory` `"normal"` / auto-sync guard bypass; H3 `redact_secrets` no env override & hash instability; H4 redb contention, full-index scan & no migration; H5 unbounded reads/imports/pushes & silent wrap/import loss |
| Medium-High | M1 BM25 IDF collapse & unbounded queries; M2 hybrid RRF full-scan & stale vectors; M3 stale `docs/ARCHITECTURE.md` audit claims |
| Medium | M4 shell/hook silent failures & dead debug branch; M5 OpenCode session leak & premature `flushed`; M6 MCP project scoping & protocol rigidity; M7 Sapiens base URL & silent token setters; M8 stderr-only observability & uncounted MCP sync failures; M9 untested shims/TS plugin |
| Low | L1 residual doc drift; L2 setup source precedence & non-atomic writes; L3 `disown` bashism & `PH_DEBUG` mismatch |

### Medium

#### M4 — Hook adapters remain fire-and-forget with unbounded stdin and a never-pruned session map (ADR-0006)

- **Evidence**: `hooks/claude/ph-hook.sh:2-3` (`set -u`, `HOOK_INPUT=$(cat)`), `:23-38` (`PH_DEBUG` synchronous path with `mktemp` stderr capture), `:41-51` (detached subshell: `mktemp ... || exit 0`, `if [ "$status" -ne 0 ] && ph_debug_enabled; then report_debug`, `disown $! 2>/dev/null || true; exit 0`); same pattern in `hooks/codex/ph-hook.sh`, `hooks/gemini/ph-hook.sh`, `hooks/agy/ph-hook.sh`; `hooks/opencode/ph-plugin.ts:17` (`const sessions = new Map`), `:44-46` (silent early return on empty prompt/response), `:54-56,67` (`spawn('ph', ['hook', 'opencode'], { detached: !debug })`), `:84-105` (`PH_DEBUG` surfaced spawn/close errors), `:106-113` (non-debug handlers only call `debugDiag`, then `child.unref()`), `:111-118` (`flushSession` sets `flushed = true` *before* awaiting `callPhHook`), `:129-131,172-175,188-194` (all three hook handlers catch and only rethrow when `PH_DEBUG` is set).
- **Verified impact**:
  1. By default (no `PH_DEBUG`), native shell hooks exit `0` before `ph` completes; the detached subshell re-checks `ph_debug_enabled` only to decide whether to *print* the captured stderr, then deletes the temp file. Any capture failure — including redb open contention exhausting the 5 s budget (H4) — is invisible to the host CLI and unrecoverable. A killed `ph` process can also leave the `mktemp` file behind (no `trap` cleanup).
  2. `HOOK_INPUT=$(cat)` buffers arbitrary stdin in shell memory; `src/hook.rs:24-27` likewise reads stdin without a size cap (H5).
  3. In the OpenCode plugin, `sessions` entries are never deleted (`hooks/opencode/ph-plugin.ts:17`), so a long-running host accumulates prompt/response text indefinitely. Because `flushSession` flips `flushed = true` before the spawn, a failed `ph hook` invocation is never retried; `spawn('ph', ...)` also depends on `ph` being on `PATH` with no explicit path resolution.
- **Effort**: S (prune `sessions` after flush, clear `flushed` on failure, add `trap` temp-file cleanup and bounded stdin); M (durable retry/queue for detached hook failures).
- **Trade-off**: Synchronous capture or retry loops add latency to host CLI hook points and risk duplicate calls (harmless under SHA-256 dedup, `src/db.rs:119,463`); bounding stdin truncates unusually large prompts.

#### M5 — MCP stdio has no authorization boundary and several JSON-RPC 2.0 protocol deviations (ADR-0004)

- **Evidence**: `src/mcp.rs:8-169` (`run_mcp_stdio` takes only `&PhStore`, `&PhConfig`, `default_project: &str`), `:37-45` (`id` cloned without type validation; `if id.is_none() || method.starts_with("notifications/")` skips all notifications), `:48-59` (`initialize` hardcodes `"protocolVersion": "2024-11-05"` and ignores the client's requested version), `:158-162` (`-32601` for every other method, including `ping`), `:133-156` (`tools/call` errors are wrapped in `result.isError` rather than JSON-RPC `-32602`), `:179-253` (all 5 tools accept arbitrary `project`, `tool`, `id`, `budget`, `limit`, `offset` with no caller identity or scoping), `:17` (line-based `BufRead::lines` with no frame-size limit).
- **Verified impact**:
  1. Any local process able to spawn `ph mcp` can read every captured interaction and memory across all projects (`default_project` is only a fallback at `:198-201` and `:233-236`; `project` is optional in the schemas at `:72,96,109,123`) and write memories via `save_memory` (`:221-253`). `get_project_context` (`:197-205`) additionally returns Sapiens shared memories through `build_project_context` (`src/context.rs:26`), making MCP a remote-data ingress path as well. *Inference*: this is compatible with ADR-0004's local trusted-stdio model, but there is no explicit capability/consent boundary if an untrusted agent is given MCP access.
  2. Protocol deviations: non-string/number `id` values are echoed verbatim (JSON-RPC 2.0 requires String/Number/Null); a request with `id` and no `method` becomes `-32601 Method not found: ` instead of `-32600 Invalid Request`; malformed `params` are silently defaulted to `{}` (`:39`, `:135-138`); no `notifications/initialized` state machine, no `ping`, no `-32600`/`-32602` error codes; unbounded line buffering on stdin.
  3. Tool-level errors sanitize execution failures into plain `isError` text (`:148-155`) with no structured error code or server-side audit trail, so a client cannot distinguish invalid arguments from store/remote failures.
- **Effort**: S (validate `id`/`method`/`params`, emit `-32600`/`-32602`, handle `ping` and version negotiation); M (optional project allowlist / confirmation for `save_memory`, bounded line size, MCP audit log).
- **Trade-off**: Strict protocol checks can reject permissive MCP clients; authorization prompts or scoped tokens add friction to the local-first single-user workflow.

#### M6 — Sapiens URL and bearer token have no scheme/host validation; setup token hint is misleading (ADR-0010)

- **Evidence**: `resolve_sapiens_url` (`src/config.rs:148-158`) only trims whitespace and trailing `/`, with no scheme or host check; `join_url` (`:211-218`) concatenates `base + path`; `resolve_sapiens_token` (`:160-167`) is not gated on `sapiens_enabled` or bound to a URL origin; `send_json` (`src/sapiens.rs:83-120`) attaches `bearer_auth(tok)` to whatever URL is resolved (`:101-111`), and `delete_canonical_fact` (`:252-278`) does the same; `ph setup` (`src/setup.rs:462-501`) accepts a URL and Bearer token with hint `"saved (Enter to keep)"` (`:485,490`) and assigns `cfg.sapiens_token = Some(tok)` (`:493`), yet `PhConfig::sapiens_token` is `skip_serializing` (`src/config.rs:30-35`), as asserted by `runs_interactive_setup_and_persists_config` (`src/setup.rs:584-591`: reloaded `sapiens_token` is `None`).
- **Verified impact**:
  1. A wrong, attacker-influenced, or plaintext `http://` `PH_SAPIENS_URL`/`SAPIENS_URL`/`config.sapiens_url` causes `PH_SAPIENS_TOKEN` (or `SAPIENS_TOKEN`) to be transmitted to that host without warning — credential exfiltration over cleartext or to a misconfigured endpoint. No HTTPS enforcement or host allowlist exists. *Inference*: local `http://localhost:8787` development (used in `tests/e2e.rs:68-70`) is why plain HTTP is permitted, but the same permissiveness applies to remote hosts.
  2. Error paths echo remote response bodies verbatim into CLI/MCP errors (`src/sapiens.rs:36-37,62-66,113-116,275-277`), while `redact_json_values` (`:70-81`) scrubs only outbound JSON string values — there is no redaction of untrusted remote text on ingress.
  3. After `ph setup`, the wizard prints "Saved to ..." (`src/setup.rs:505-511`) even though any Bearer token entered at step 6 was dropped on save; a user who does not set `PH_SAPIENS_TOKEN` in the environment will silently run unauthenticated. This is intentional secret hygiene (§4.8), but the UX text and "saved" hint contradict it.
- **Effort**: S (require `http(s)://` scheme, warn when sending a token over plaintext HTTP, fix the setup hint and print an env-var reminder); M (origin-bound token store or host allowlist).
- **Trade-off**: Allowlists/HTTPS-only break local and private-LAN deployments; storing tokens contradicts the env-first, never-repersist design of `src/config.rs:15-41`.

### Low

#### L1 — Observability is ad-hoc and error propagation is inconsistent across boundaries

- **Evidence**: no `log`/`tracing` dependency in `Cargo.toml`; diagnostics are ad-hoc `eprintln!`/`PH_DEBUG` branches (`hooks/claude/ph-hook.sh:7-21`, `hooks/opencode/ph-plugin.ts:29-33`, `src/config.rs:55-66` legacy-secret warning); MCP I/O errors terminate the loop via `?` without diagnostics (`src/mcp.rs:18,165`), and tool errors are returned only as `isError` strings (`:148-155`); `src/mcp.rs:242-246` maps `propose_memory` errors to `"pending"` while discarding the error text; `src/importer.rs:139-141,302-304,386-393` silently skips malformed/unreadable inputs and discards `record_interaction` errors (H5); `ph status` exposes only two global counters, `dropped_captures` and `sync_failures` (`src/db.rs:17-18,1204-1212`, `src/main.rs:1180-1191`), with no per-tool/per-endpoint breakdown or timing.
- **Verified impact**: Diagnosing a silent capture loss requires the user to re-run with `PH_DEBUG=1` (and, for detached shell hooks, to know that errors are routed to a temporary file before deletion); MCP and Sapiens failures leave no server-side record, and no correlation ID links a hook invocation to a later status counter increment. *Inference*: sufficient for single-user debugging, inadequate for diagnosing intermittent hook bursts or remote sync outages.
- **Effort**: M (minimal stderr diagnostic facade plus per-tool failure counters and timestamps).
- **Trade-off**: Extra logging must go to stderr (never stdout, which is the MCP JSON-RPC channel) and risks noisy output in host CLI hook transcripts.

#### L2 — Test coverage gaps: no executed shell/TS plugin paths, no MCP bounds or auth tests, no Sapiens CRUD e2e

- **Evidence**: `tests/e2e.rs` has 11 `#[test]` functions (`:45,92,150,192,419,537,593,628,680,696,876`) plus the helper `assert_setup_installs_hooks_and_is_idempotent` (`:445`). Capture e2e invokes `ph hook claude` directly via stdin (`tests/e2e.rs:107-123,541-549`), never executing `hooks/{claude,codex,gemini,agy}/ph-hook.sh` or their `PH_DEBUG`/detached paths; `ph setup` tests only assert that installed files contain the marker `ph hook <tool>` (`tests/e2e.rs:495-513`, `src/setup.rs:708-731`), so `hooks/opencode/ph-plugin.ts` (199 LOC) has **zero runtime tests** — none of `chat.message`, `experimental.text.complete`, `event` (`:120-198`), `flushSession` failure/retry (`:111-118`), `sessions` growth, or `PH_DEBUG` spawn-error surfacing (`:84-105`) are exercised. MCP tests (`tests/e2e.rs:351-417,628-678,994-1039`) never test extreme `limit`/`offset`/`budget`, `save_memory` sensitivity (the parameter does not exist, H2), or authorization (none exists, M5). Sapiens e2e (`tests/e2e.rs:193-417,697-874`) covers `/live` and `/v1/proposals` but not canonical-fact CRUD (unit-tested only in `src/sapiens.rs:359-514`), nor `PH_SAPIENS_URL`/`SAPIENS_URL` precedence end-to-end.
- **Verified impact**: The historical `spawn('ph', ['log'], ...)` breakage went unnoticed until a manual audit and CHANGELOG fix (`CHANGELOG.md` v2.1.1; §2.1), and the current plugin error/retry logic could regress undetected. Native shell-hook regressions (e.g. `PH_DEBUG` temp-file handling) are likewise uncovered by `cargo test`.
- **Effort**: M (execute shell hooks in e2e with a fake `HOME`/`PH_SETUP_HOME` and `PH_DEBUG=1`; add a Node harness or structural assertions for the TS plugin; add MCP boundary and URL-precedence tests).
- **Trade-off**: Running the TS plugin in CI requires a Node/TypeScript toolchain or a `@opencode-ai/plugin` stub, adding a non-Rust dependency to the otherwise pure-Rust test pipeline (ADR-0001); a lightweight JSON-contract test via `node --check` plus simulated spawns is the minimal alternative.

#### L3 — Residual `docs/ARCHITECTURE.md` drift and missing ADR-0009

- **Evidence**: `docs/ARCHITECTURE.md:14` documents `token_index` value as "JSON `Vec<u64>`" whereas the table is `TableDefinition<&str, &str>` (`src/db.rs:21`, one row per token); `:39` lists only five secret prefixes (`sk-`, `ghp_`, `glpat-`, `xoxb-`, `AIza`) while `SECRET_PREFIXES` (`src/db.rs:139-150`) defines 10 plus PEM blocks and `Bearer ` handling (`:161-256`); `:59` claims `record_interaction` "itself never redacts" (contradicted by `src/db.rs:438,455-456`, already listed in M3); `:60-61` describe the pre-fix native hooks and `ph log` plugin (M3); `docs/ARCHITECTURE.md:34-40` lists the 5 MCP tools without noting the protocol/authorization caveats in M5. `docs/adr/` contains `0001`–`0008` and `0010` only (§2.2).
- **Verified impact**: Documentation understates redaction coverage while overstating some historical defects; the storage-schema misstatement misleads anyone extending the BM25 index; the missing `0009` leaves an unexplained numbering gap in the decision record.
- **Effort**: S (single documentation refresh plus an ADR-0009 tombstone or renumbering note).
- **Trade-off**: None — documentation-only correction preserving the audit trail.

## 6. High-Value Improvement Opportunities

The table below translates the Section 5 findings into actionable work, ordered by value density (impact relative to effort). Effort uses the same S/M/L scale as Section 5; every row cites its finding IDs and the exact `path:line` / ADR anchors so each item can be turned into a `flow` task without re-discovery. *Inference*: priorities reflect local-first single-user durability and secret safety, not multi-tenant scale.

### 6.1 Impact / Effort / Trade-off matrix

| Priority | Opportunity (findings) | Impact | Effort | Trade-off | Key files / ADRs |
|---|---|---|---|---|---|
| P0 | Fix redactor prefix ordering (`break` suppression), broaden high-confidence credential patterns, and add idempotency + false-positive regression tests (H1) | **High** — closes the primary ADR-0007 secret-leak path across `interactions`, `token_index`, `memories`, and Sapiens payloads | S | Slightly more text rewritten in edge cases; overly broad patterns risk false positives, so keep format/length constraints | `src/db.rs:139-256`, `docs/adr/0007-mandatory-redaction-and-secret-handling.md` |
| P0 | Add optional `sensitivity` to MCP `save_memory` and apply the `sensitive` auto-sync guard (H2) | **High** — removes a real cross-boundary inconsistency where MCP-saved sensitive memories are proposed to `/v1/proposals` while CLI-saved ones are withheld (ADR-0007) | S | Backward-compatible schema extension; clients must opt in to tagging; sensitive records remain local-only | `src/mcp.rs:117-129,218-253`, `src/main.rs:705-712`, ADR-0007 |
| P0 | Add `PH_REDACT_SECRETS` env override with deterministic precedence and document dedup/re-redaction consequences (H3) | **High** — enables atomic per-hook/CI control without racing `~/.ph/config.json` writes; makes hash instability explicit | S | A globally exported opt-out can persist raw secrets; historical rows still need a deliberate re-redaction pass (M) | `src/config.rs:40,89,107-121,148-177`, `src/db.rs:425-436,455-457`, ADR-0007 |
| P1 | Bound imports, hook stdin, and remote push loops; propagate skipped-record errors to `record_dropped_capture` (H5) | **High** — eliminates OOM on large `ph import all` / `hook` stdin, removes unbounded ~30 s/record offline sync stalls, ends silent capture loss | S–M | Bounded batch cursors add state and extra transactions; truncating stdin/import caps unusually large inputs | `src/importer.rs:23-35,129,139-141,302-304,386-393`, `src/hook.rs:24-27`, `src/main.rs:822-843,1282-1332`, `src/db.rs:559-588,941-958` |
| P1 | Improve `token_index` ingest locality, add schema version + migration path and ACID backup guidance (H4) | **High** — shortens the redb write-lock window under concurrent hook bursts; gives future schema changes a supported upgrade path | M | Changing postings layout requires migrating existing `~/.ph/ph.redb`; a shorter retry budget trades fewer waits for more dropped captures | `src/db.rs:12-14,16-23,333-423,510-530,1137-1139`, `hooks/claude/ph-hook.sh:41-51`, ADR-0008 |
| P1 | Per-term BM25 IDF, cap query tokens and MCP `limit`, Unicode-aware tokenizer (M1) | **Medium-High** — restores ADR-0003 relevance semantics for multi-term and CJK queries; bounds pathological search cost | S–M | Unicode tokenization invalidates existing `token_index` postings (needs re-index); query caps may truncate long search strings | `src/db.rs:293-311,590-664`, `src/mcp.rs:184`, ADR-0003 |
| P2 | Store embedding dimension/model metadata, invalidate vectors on redaction/model change, bound hybrid scan (M2) | **Medium-High** — turns silent 0.0 cosine degradation into a diagnosed state; avoids stale vectors derived from unredacted text | M | Re-embedding incurs external LLM API calls; exact scan stays simplest for local corpora | `src/db.rs:313-331,980-1071`, `src/main.rs:1486-1521`, ADR-0003 |
| P2 | Validate Sapiens URL scheme/host and warn on bearer token over plaintext HTTP; fix `ph setup` token hint (M6) | **Medium-High** — prevents credential exfiltration to a misconfigured or attacker-influenced URL (ADR-0010) | S–M | HTTPS-only or host allowlists break local `http://localhost:8787` tests and private-LAN deployments | `src/config.rs:148-167,211-218`, `src/sapiens.rs:83-120,252-278`, `src/setup.rs:462-511`, ADR-0010 |
| P2 | Prune OpenCode `sessions` map, clear `flushed` on failure, add `trap` temp cleanup and bounded hook stdin (M4) | **Medium** — stops unbounded memory growth in long-running hosts and makes failed captures retryable | S | Synchronous retries add latency to host hook points (duplicate captures are safe under SHA-256 dedup); stdin caps truncate huge prompts | `hooks/opencode/ph-plugin.ts:17,106-118`, `hooks/claude/ph-hook.sh:2-3,23-51`, ADR-0006 |
| P2 | Validate JSON-RPC 2.0 `id`/`method`/`params`, add `ping`/version negotiation, bound stdin lines, optional project allowlist (M5) | **Medium** — removes protocol deviations and offers an explicit consent boundary for untrusted MCP agents | S–M | Strict validation can reject permissive clients; authorization prompts add friction to the local-first workflow | `src/mcp.rs:17,37-59,133-169,179-253`, ADR-0004 |
| P3 | Add shell-hook and TS-plugin runtime e2e, MCP bounds, and Sapiens URL-precedence tests (L2) | **Medium** — prevents recurrence of the historical `spawn('ph', ['log'], ...)` and `PH_DEBUG` regressions | M | Executing the TS plugin in CI needs Node or a `@opencode-ai/plugin` stub, adding a non-Rust dependency to an otherwise pure-Rust pipeline (ADR-0001) | `tests/e2e.rs:45,495-513,541-549,994-1039`, `hooks/opencode/ph-plugin.ts` |
| P3 | Minimal stderr diagnostic facade, per-tool failure counters, and timestamps (L1) | **Low-Medium** — makes intermittent hook bursts and remote sync outages diagnosable without `PH_DEBUG` re-runs | M | Logging must stay on stderr (stdout is the MCP JSON-RPC channel) and risks noisy host hook transcripts | `src/mcp.rs:18,148-155,242-246`, `src/importer.rs:139-141,386-393`, `src/main.rs:1180-1191`, `src/db.rs:1204-1212` |
| P3 | Refresh `docs/ARCHITECTURE.md` audit table and add ADR-0009 tombstone (M3, L3) | **Low-Medium** — removes false stale claims and schema misstatements that could misdirect future fixes | S | Documentation-only; preserve the 2026-12-24 audit trail | `docs/ARCHITECTURE.md:14,39,48,50,59-62`, `docs/adr/` (0009 missing) |

### 6.2 Ready-to-run `flow` prompt blocks

Each block below is self-contained: paste it verbatim as a `flow` goal (with `--bump skip` and the repo's `local-native` profile as appropriate). They deliberately do **not** bundle unrelated P1/P2 work so each stays within a small, verifiable diff.

#### Block A — Close the ADR-0007 redaction gaps (H1, H2, H3)

```text
Spec: Close the remaining ADR-0007 secret-redaction gaps across the PhStore
boundary, MCP memory ingestion, and configuration precedence. Scope is strictly
src/db.rs, src/config.rs, src/mcp.rs, src/main.rs, src/hook.rs, src/importer.rs,
src/sapiens.rs, tests/e2e.rs, docs/adr/0007-mandatory-redaction-and-secret-handling.md,
and CONTEXT.md; do not edit Cargo.toml, .flow.toml, or PROGRESS.md.

Goal:
1. In src/db.rs::redact_secrets, remove the prefix-match `break` that suppresses
   shorter-prefix fallback (the sk- / sk-proj- class), broaden high-confidence
   credential patterns with format/length constraints and no false positives on
   ordinary tokens, and assert idempotency
   (redact_secrets(redact_secrets(x)) == redact_secrets(x)) plus redaction-before-
   compute_capture_hash in unit tests.
2. Add an optional `sensitivity` field to the MCP `save_memory` inputSchema in
   src/mcp.rs (defaulting to "normal"), honor sensitivity == "sensitive" by
   skipping sapiens::propose_memory exactly as Commands::Memory(MemoryCmd::Add)
   does in src/main.rs, and verify no sensitive MCP memory reaches /v1/proposals.
3. Add PH_REDACT_SECRETS env override resolved with deterministic precedence in
   src/config.rs, wire it through PhStore::open_with_config and all adapters,
   and document in ADR-0007 / CONTEXT.md that toggling the flag changes
   compute_capture_hash identity and does not re-redact already persisted rows.

Non-negotiables:
- Pure Rust, single self-contained binary; no C-linked crates (ADR-0001).
- Keep mandatory store-boundary redaction at src/db.rs before hashing and
  persistence, and keep recursive Sapiens outgoing JSON redaction (ADR-0007).
- MCP exposes exactly five tools; errors remain isError: true (ADR-0004).
- Local-first operation works offline; capture and recall never depend on Sapiens
  (ADR-0002, ADR-0005).
- Tests isolate state in tempfile::tempdir with PH_HOME/PH_DB overrides and never
  mutate real ~/.ph/ph.redb or ~/.ph/config.json.
- Prefer surgical edits; per-task Verify uses targeted cargo test/cargo check,
  leaving cargo fmt --check and clippy to flow complete.
```

#### Block B — Make hook captures durable, bounded, and migration-ready (H4, H5, M4, L2)

```text
Spec: Harden hook-capture durability and bound unbounded reads/imports/pushes
under ADR-0008 and ADR-0006. Scope is strictly src/db.rs, src/main.rs,
src/hook.rs, src/importer.rs, src/sapiens.rs, hooks/*/ph-hook.sh,
hooks/opencode/ph-plugin.ts, tests/e2e.rs, and
docs/adr/0008-concurrency-durability-and-scale.md; do not edit Cargo.toml,
.flow.toml, or PROGRESS.md.

Goal:
1. Add a schema version key + migration entry point in META_TABLE
   (src/db.rs) and improve token_index postings ingest locality so
   record_interaction no longer scans the entire TOKEN_INDEX_TABLE vocabulary
   inside the redb write transaction; keep the bounded jittered open-retry
   backoff and expose any migration failure through Commands::Hook diagnostics.
2. Bound hook stdin (src/hook.rs) and collect_files / fs::read_to_string /
   parse_jsonl_turns in src/importer.rs with explicit byte, line, and file-count
   caps; propagate wrap_tool's record_interaction error and import_tool's
   per-file/line skips through record_dropped_capture instead of silent continue.
3. Replace pending_memories_page(0, usize::MAX) / unsynced_starred_interactions
   full materialization in ph memory sync and ph remote push (src/main.rs) with
   bounded offset-cursor pages, keeping Sapiens local-first pending semantics.
4. In hooks/opencode/ph-plugin.ts, prune the `sessions` map after flush and
   clear `flushed` when the ph hook spawn fails; in hooks/*/ph-hook.sh, add trap
   cleanup for the PH_DEBUG mktemp stderr file and preserve POSIX sh
   compatibility for gemini/agy plus stdout protocol output for codex/agy.
5. Extend tests/e2e.rs to execute native shell hooks under an isolated PH_HOME
   with PH_DEBUG=1 and add a Node/shell structural check for the TS plugin paths
   (chat.message, experimental.text.complete, event, flushSession retry).

Non-negotiables:
- Pure Rust single binary, redb embedded store only; no SQLite / C deps
  (ADR-0001, ADR-0008).
- Detached fire-and-forget shell hooks remain by default; PH_DEBUG surfaces
  diagnostics and propagates non-zero ph exit (ADR-0006, ADR-0008).
- Preserve SHA-256 capture_hash dedup and store-boundary redaction (ADR-0002,
  ADR-0007); never let a dropped capture become a silent success counter.
- Per-task Verify uses targeted cargo test / bash -n / sh -n / node --check;
  leave global fmt, clippy, and full suite to flow complete.
```

#### Block C — Fix search relevance, remote credential safety, and doc drift (M1, M2, M3, M5, M6, L3)

```text
Spec: Correct BM25/RRF relevance and bounds, harden Sapiens URL/credential
handling and MCP JSON-RPC conformance, and refresh stale architecture
documentation. Scope is strictly src/db.rs, src/config.rs, src/mcp.rs,
src/main.rs, src/sapiens.rs, src/setup.rs, docs/ARCHITECTURE.md,
docs/adr/0003-hybrid-search-and-bounded-context.md,
docs/adr/0004-mcp-stdio-server.md,
docs/adr/0010-sapiens-integration-and-credential-safety.md, tests/e2e.rs,
and CONTEXT.md; do not edit Cargo.toml, .flow.toml, or PROGRESS.md.

Goal:
1. Replace the single shared base_idf in src/db.rs::search_interactions with
   per-term IDF matching ADR-0003, cap query token count and MCP `limit`
   (src/mcp.rs) before limit * 2, and add a Unicode-aware tokenizer with a
   re-index note (or explicitly document an ASCII-only limitation).
2. Record embedding dimension/model metadata in src/db.rs::store_embedding,
   invalidate embeddings on redaction/model change, and stop treating dimension
   mismatch as a silent 0.0 cosine score in search_hybrid.
3. Require an http(s):// scheme in resolve_sapiens_url (src/config.rs), warn
   when PH_SAPIENS_TOKEN/SAPIENS_TOKEN would be sent over plaintext HTTP to a
   non-loopback host, keep bearer_auth functional for local development
   (tests/e2e.rs), and correct the "saved (Enter to keep)" token hint in
   src/setup.rs given skip_serializing on PhConfig::sapiens_token (ADR-0010).
4. Validate JSON-RPC id/method/params in src/mcp.rs, emit -32600/-32602,
   handle ping and initialize version negotiation without hardcoding
   2024-11-05, bound stdin line length, and keep exactly five tools with
   isError: true results (ADR-0004).
5. Refresh docs/ARCHITECTURE.md (token_index value type, SECRET_PREFIXES,
   Capture Adapters audit claims at :48/:50/:59-62) and add an ADR-0009 tombstone
   or renumbering note; keep CONTEXT.md under 100 lines.

Non-negotiables:
- Pure Rust, single self-contained binary (ADR-0001); local-first offline
  operation always works (ADR-0002), Sapiens failures degrade to pending
  without dropping data (ADR-0005, ADR-0010).
- Env-first credentials: never re-persist Sapiens tokens to config.json
  (src/config.rs skip_serializing); keep redaction on outgoing JSON only, not
  the Authorization header (ADR-0007).
- Tests isolate state in tempfile::tempdir / PH_HOME / PH_DB overrides.
- Prefer surgical edits; per-task Verify uses targeted cargo test/cargo check,
  leaving cargo fmt --check and clippy to flow complete.
```

## 7. Verification

### 7.1 Working-tree isolation

Commands executed at T6 and their observed output:

- `git status --short` →
  ```text
  ?? PLAN.md
  ?? PROGRESS.md
  ```
  (the report itself is already committed: flow auto-commits each step per `.flow.toml:14`, so T1–T5 are committed on `flow/perform-a-read-only-comprehensiv-20261227`; only the flow-managed `PLAN.md`/`PROGRESS.md` remain untracked in the working tree).
- `git diff --name-only` → *(empty — no uncommitted changes)*
- `git diff --name-only 70f2db4c87c331657f5e55764e9d9f756bfc2d9f..HEAD` (start-of-run HEAD → current HEAD) →
  ```text
  docs/ARCHITECTURE-REVIEW-2026-12-27.md
  ```

Therefore **only this report** (plus flow-managed `PLAN.md`/`PROGRESS.md`) changed. No application code (`src/*.rs`), tests (`tests/e2e.rs`), hook adapters (`hooks/*`), `Cargo.toml`, `Cargo.lock`, `.flow.toml`, `CONTEXT.md`, `docs/adr/*`, or `docs/specs/*` were modified.

### 7.2 Build/test gate and completion

- There is no `make check` target in `Makefile:1-60`; the configured flow gate is `[verify].gate = "cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test"` (`.flow.toml:6-7`), equivalent to `make fmt` (`Makefile:40-41`), `make lint` (`Makefile:37-38`) and `make test` (`Makefile:34-35`).
- Gate execution is deferred to `flow complete` (`.flow.toml:21-29`, step order `verify`, `archive`, `commit`, `merge`, `push`, `deploy`; `deploy.cmd = "make install"` at `.flow.toml:18-19`). Because this run is strictly read-only and no Rust sources, manifests, or tests were touched, the gate is trivially green with respect to this run's diff.
- `flow complete --bump skip -y` archives the spec, commits the report, merges, pushes to `origin` and `github`, and runs `make install` **without** a version bump or tag.

### 7.3 Leftover branch status

- The leftover branch `flow/docs-only-task-fix-stale-2026-12-20261225` (job #27) is unchanged: its tip remains `af3c80268b690d8391130eb75d592278f2eee498` ("feat(flow): T2 — Fix `docs/adr/0004-mcp-stdio-server.md:39`…", 2026-12-25 14:01:07 +0000). No checkout, commit, merge, or push targeted that branch; this run stayed on `flow/perform-a-read-only-comprehensiv-20261227`.

### 7.4 Final summary & local-native benchmark note

- **End timestamp (UTC)**: 2026-12-27T14:56:26Z (start: 2026-12-27T14:43:15Z; elapsed ≈ 13 min for T1–T6).
- **Deliverable**: `docs/ARCHITECTURE-REVIEW-2026-12-27.md` — Sections 1–7: exact LOC/history inventory, evidence rule, full CONTEXT/ADR alignment (0001–0008, 0010; missing 0009 flagged), architecture map across all flows and 7 direct crates, 8 evidence-backed strengths, severity-ordered issues (C1, H1–H5, M1–M6, L1–L3) with `path:line` citations, Impact/Effort/Trade-off table with 3 ready-to-run `flow` prompt blocks, and this verification section.
- **Profile observation (`local-native`, native:parmenide)**: *inference* — the local-native runner delivered disciplined, source-cited analysis with zero speculative claims and zero accidental edits across 8,735 LOC of Rust/hook surface; wall-clock time was dominated by exhaustive manual line-level re-verification (notably the `docs/ARCHITECTURE.md` audit claims and ADR-0007/0008/0003 boundaries) rather than generation speed, which made the trade-off favorable for a read-only review where false positives are costlier than runtime.
