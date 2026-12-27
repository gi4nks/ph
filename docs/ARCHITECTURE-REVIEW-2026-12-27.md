# PH Architecture Review — 2026-12-27

## Run Metadata

- **Start timestamp (UTC)**: 2026-12-27T12:02:09Z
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

- `git log --oneline | wc -l` → **121 commits** on the current branch history.
- Local branches: `feat/oss-hardening-schema-v6`, `flow/docs-only-task-fix-stale-2026-12-20261225` (leftover from job #27 — explicitly not modified), `flow/perform-a-read-only-comprehensiv-20261227` (this run), `github-main`, `github-pr/ph-2026-10-09`, `github-sync/ph-2026-10-09`, `main`, `ph-memory-workflow-consolidation-2026-11-06`.
- Remotes: `origin` (main) and `github` (main + feat/oss-hardening-schema-v6, github-pr/ph-2026-10-09, github-sync/ph-2026-10-09, ph-memory-workflow-consolidation-2026-11-06).
- HEAD at run start: `9f63278d97b4eae59da1505c71609f22ce55c687` ("Merge branch 'main' into github-main").

### 1.4 Scope of analysis

Inputs (all read-only): `CONTEXT.md`, `AGENTS.md`, `README.md`, `CHANGELOG.md`, `.flow.toml`, `Makefile`, `Cargo.toml`, `docs/ARCHITECTURE.md`, all ADRs in `docs/adr/` (`0001`–`0008`, `0010`; **note: ADR `0009` is missing from the index**), `docs/hooks.md`, `docs/ph-manual.md`, all of `src/`, `hooks/`, `tests/`, and git history. Subsequent sections map each ADR to verified code, produce the architecture map, and list severity-ordered findings with exact `file:line` citations.