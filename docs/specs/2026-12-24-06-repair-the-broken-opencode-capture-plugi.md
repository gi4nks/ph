# Spec: Repair the broken OpenCode capture plugin and make `ph setup <target>` actually install hooks, aligning ADR-0006 and docs with real behavior (S6, S7).

- **Date**: 2026-12-24 17:20:06 +0000
- **Branch**: flow/repair-the-broken-opencode-captu-20261224
- **Status**: Completed (5/5 tasks)

## Goal

Repair the broken OpenCode capture plugin and make `ph setup <target>` actually install hooks, aligning ADR-0006 and docs with real behavior (S6, S7).

## Non-Negotiable Constraints

- Scope strictly limited to `hooks/opencode/`, `hooks/*/ph-hook.sh`, `src/setup.rs`, `src/main.rs`, `src/hook.rs`, `tests/e2e.rs`, `docs/hooks.md`, `docs/adr/0006-hook-import-wrap-capture.md`, `CONTEXT.md`; do not edit `PROGRESS.md` or files outside this list.
- Pure-Rust single binary, local-first, embedded `redb` only (ADR-0001/0002); no C dependencies and no hard Node/TS requirement for hook capture. All capture paths keep funneling into `PhStore::record_interaction` with SHA-256 `capture_hash` dedup and mandatory store-boundary redaction under `cfg.redact_secrets` (ADR-0007).
- Hook installation must be idempotent, merge into target host config while preserving unrelated user hooks, and support `--dry-run` and `--force`; keep `print_hook_setup` as fallback guidance.
- OpenCode plugin must spawn `ph hook opencode` with `{tool, prompt, response, workdir, metadata}` and surface failures under `PH_DEBUG` instead of silent catch blocks.
- `CONTEXT.md` stays under 100 lines (`.flow.toml` `[context]`), removing stale end-to-end redaction and "every source produces consistent, safe records" claims; document real `ph setup` installation and `ph hook opencode` capture.
- Prefer surgical `edit` changes over full-file rewrites; never combine a public signature/concurrency/contract change with call-site migration and test updates in the same task; no `#[deprecated]` / `@deprecated` shims.
- Per-task `Verify:` commands are fast and targeted (including type-check for Rust edits); leave global strict lints (`cargo clippy --all-targets -- -D warnings`, `make check`) and the full suite/build to `flow complete`. Keep tests isolated in `TempDir` and never mutate `~/.ph/ph.redb` or `~/.ph/config.json`.

## Tasks

- [x] **T1**: Replace spawn("ph", ["log"], ...) in hooks/opencode/ph-plugin.ts with spawn("ph", ["hook", "opencode"], ...) (the payload {tool, prompt, response, workdir, metadata} already matches run_hook stdin), surface errors under PH_DEBUG instead of silent catch blocks, and add a Rust unit test proving the plugin JSON payload is captured by run_hook. | Files: hooks/opencode/ph-plugin.ts, src/hook.rs | Verify: `cargo test --lib hook::tests`
- [x] **T2**: Update hooks/opencode/install.sh and docs/hooks.md to remove the hard Node/TS installation requirement (ship or fetch the shim directly) and document the ph hook opencode command used by the plugin. | Files: hooks/opencode/install.sh, docs/hooks.md | Verify: `bash -n hooks/opencode/install.sh`
- [x] **T3**: Make ph setup <target> (claude, codex, gemini, agy, opencode, all) actually install hook scripts from hooks/ into the target host config with idempotent merge preserving unrelated user hooks, supporting --dry-run and --force; keep print_hook_setup as fallback guidance. | Files: src/setup.rs, src/main.rs | Verify: `cargo test --lib setup::tests`
- [x] **T4**: Add an E2E test asserting ph setup <target> installs the hook and is idempotent on re-run, and update docs/hooks.md to reflect real activation. | Files: tests/e2e.rs, docs/hooks.md | Verify: `cargo test --test e2e e2e_bare_guide_doctor_and_setup_hook_targets`
- [x] **T5**: Update ADR-0006 and CONTEXT.md to remove stale end-to-end redaction and every source produces consistent, safe records claims and document real ph setup installation plus ph hook opencode capture; keep CONTEXT.md under 100 lines. | Files: docs/adr/0006-hook-import-wrap-capture.md, CONTEXT.md | Verify: `flow context check`

## Execution Log

# Progress Log

## Goal
Repair the broken OpenCode capture plugin and make ph setup actually install hooks, aligning ADR-0006 and docs (S6, S7). Scope: hooks/opencode/, hooks/*/ph-hook.sh, src/setup.rs, src/main.rs, src/hook.rs, tests/e2e.rs, docs/hooks.md, docs/adr/0006-hook-import-wrap-capture.md, CONTEXT.md only; do not edit PROGRESS.md. - [ ] **T1**: Replace spawn("ph", ["log"], ...) in hooks/opencode/ph-plugin.ts with spawn("ph", ["hook", "opencode"], ...) (the payload {tool, prompt, response, workdir, metadata} already matches run_hook stdin), surface errors under PH_DEBUG instead of silent catch blocks, and add a Rust unit test proving the plugin JSON payload is captured by run_hook. | Files: hooks/opencode/ph-plugin.ts, src/hook.rs | Verify: `cargo test --lib hook::tests` - [ ] **T2**: Update hooks/opencode/install.sh and docs/hooks.md to remove the hard Node/TS installation requirement (ship or fetch the shim directly) and document the ph hook opencode command used by the plugin. | Files: hooks/opencode/install.sh, docs/hooks.md | Verify: `bash -n hooks/opencode/install.sh` - [ ] **T3**: Make ph setup <target> (claude, codex, gemini, agy, opencode, all) actually install hook scripts from hooks/ into the target host config with idempotent merge preserving unrelated user hooks, supporting --dry-run and --force; keep print_hook_setup as fallback guidance. | Files: src/setup.rs, src/main.rs | Verify: `cargo test --lib setup::tests` - [ ] **T4**: Add an E2E test asserting ph setup <target> installs the hook and is idempotent on re-run, and update docs/hooks.md to reflect real activation. | Files: tests/e2e.rs, docs/hooks.md | Verify: `cargo test --test e2e e2e_bare_guide_doctor_and_setup_hook_targets` - [ ] **T5**: Update ADR-0006 and CONTEXT.md to remove stale end-to-end redaction and every source produces consistent, safe records claims and document real ph setup installation plus ph hook opencode capture; keep CONTEXT.md under 100 lines. | Files: docs/adr/0006-hook-import-wrap-capture.md, CONTEXT.md | Verify: `flow context check`

Next task: done

## T1 — Replace spawn("ph", ["log"], ...) in hooks/opencode/ph-plugin.ts with spawn("ph", ["hook", "opencode"], ...) (the payload {tool, prompt, response, workdir, metadata} already matches run_hook stdin), surface errors under PH_DEBUG instead of silent catch blocks, and add a Rust unit test proving the plugin JSON payload is captured by run_hook. [2026-12-24 17:12:18]
- **Verify**: `cargo test --lib hook::tests` passed (auto-verified by `flow`).

## T2 — Update hooks/opencode/install.sh and docs/hooks.md to remove the hard Node/TS installation requirement (ship or fetch the shim directly) and document the ph hook opencode command used by the plugin. [2026-12-24 17:13:15]
- **Verify**: `bash -n hooks/opencode/install.sh` passed (auto-verified by `flow`).

## T3 — Make ph setup <target> (claude, codex, gemini, agy, opencode, all) actually install hook scripts from hooks/ into the target host config with idempotent merge preserving unrelated user hooks, supporting --dry-run and --force; keep print_hook_setup as fallback guidance. [2026-12-24 17:16:35]
- **Verify**: `cargo test --lib setup::tests` passed (auto-verified by `flow`).

## T4 — Add an E2E test asserting ph setup <target> installs the hook and is idempotent on re-run, and update docs/hooks.md to reflect real activation. [2026-12-24 17:18:06]
- **Verify**: `cargo test --test e2e e2e_bare_guide_doctor_and_setup_hook_targets` passed (auto-verified by `flow`).

## T5 — Update ADR-0006 and CONTEXT.md to remove stale end-to-end redaction and every source produces consistent, safe records claims and document real ph setup installation plus ph hook opencode capture; keep CONTEXT.md under 100 lines. [2026-12-24 17:19:44]
- **Verify**: `flow context check` passed (auto-verified by `flow`).
