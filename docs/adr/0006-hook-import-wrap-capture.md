# ADR-0006: Hook, import, and wrap capture adapters for AI CLIs

## Status
Accepted

## Date
2025-01-01

## Context
`ph` needs to capture AI coding interactions from many different CLIs
(Claude Code, Codex, Gemini, Antigravity, OpenCode, and arbitrary tools).
Each source has a different integration surface: some support lifecycle hooks,
some only write session logs to disk, and some have no integration at all.

## Decision
Provide three capture adapters, all funneling into the same
`PhStore::record_interaction` pipeline (SHA-256 dedup via `compute_capture_hash`).
Redaction is applied inside the Rust process (adapters and `PhStore`) only when
`cfg.redact_secrets` is enabled (ADR-0007); the shipped shell/TS hook scripts do
not redact payloads themselves, so there is no end-to-end redaction guarantee:

1. **Hook adapter** (`src/hook.rs::run_hook`, `ph hook <tool>`): reads a JSON payload
   from stdin (when not a TTY) or CLI flags (`--prompt`, `--response`,
   `--cwd`/`--workdir`), tolerating multiple field names (`prompt`/`user_prompt`/`input`,
   `response`/`assistant_message`/`output`, `cwd`/`workdir`, `session_id`/`sessionId`);
   derives the project name from the working directory via `project_name_from_cwd`
   and skips storage when both prompt and response are empty. The OpenCode shim
   (`hooks/opencode/ph-plugin.ts`) spawns `ph hook opencode` with
   `{tool, prompt, response, workdir, metadata}` on stdin; hook errors surface
   under `PH_DEBUG`.
2. **Import adapter** (`src/importer.rs::import_tool`, `ph import <tool>`): scans
   per-tool default history locations (private `fn default_tool_paths`, e.g.
   `~/.claude/projects` JSONL, `~/.codex/sessions` JSONL, `~/.gemini/tmp` JSON,
   `~/.gemini/antigravity-cli/brain` JSONL, `~/.local/share/opencode/storage` JSON;
   also `all`) or a user-supplied `--path`, parses turns (`parse_jsonl_turns`),
   and inserts with dedup, reporting `ImportStats` (files scanned, records found,
   inserted, duplicates); supports `--dry-run`.
3. **Wrap adapter** (`src/importer.rs::wrap_tool`, `ph wrap <tool> [args...]`
   plus the `#[command(external_subcommand)]` fallback in `src/main.rs`): spawns the
   target CLI with inherited stdio, then records the invocation (prompt from
   args or `(interactive <tool> session)`, response as `exit_code=N`,
   redacted in-process when `redact_secrets` is enabled) and propagates the child
   exit code.

`ph setup <target>` (`run_setup` → `install_hooks`) installs the bundled hook
scripts from `hooks/` into the host CLI config for `claude`, `codex`, `gemini`,
`agy`, `opencode`, and `all`, merging `ph` hook entries idempotently without
removing unrelated user hooks (`--dry-run`, `--force`; `PH_SETUP_HOME` for
testing). `ph setup --guide [target]` (`print_hook_setup`) prints manual guidance
without writing files, and `hooks/opencode/install.sh` remains a standalone shim
installer requiring no separate Node/TypeScript toolchain.

## Consequences
- Positive: one capture path with shared SHA-256 dedup and config-gated in-process redaction; unknown tools are still capturable via wrap, and `ph setup` activates hooks for real.
- Negative: redaction is not end-to-end — shell/TS shims forward raw payloads to `ph hook`, `redact_secrets = false` disables redaction for all adapters, and pattern-based redaction is best-effort (ADR-0007). Import parsers are coupled to each CLI's on-disk log formats and may need updates as those formats evolve.
- Neutral: wrap captures only the invocation and exit code (not full transcripts) since stdio is inherited.

## Scope/Files (decision → code symbols)
- `src/hook.rs` — `run_hook`, `run_hook_with_stdin`, `project_name_from_cwd`, `captures_opencode_plugin_json_payload` test.
- `src/importer.rs` — `import_tool`, `wrap_tool`, `parse_jsonl_turns`, `parse_single_json_turn`, `default_tool_paths` (private), `ImportStats`, `collect_files`.
- `src/db.rs` — `PhStore::record_interaction`, `compute_capture_hash`, `redact_secrets`.
- `src/setup.rs` — `SetupOptions`, `install_hooks`, `merge_hook_config`, `write_hook_script`, `run_setup`, `run_setup_with_io`, `print_hook_setup`.
- `src/main.rs` — `Commands::Hook` / `Commands::Import` / `Commands::Wrap` / `Commands::Setup` (`guide`, `dry_run`, `force`) / `Commands::External`.
- `hooks/*/ph-hook.sh`, `hooks/opencode/install.sh`, `hooks/opencode/ph-plugin.ts` — shipped hook entry points; `docs/hooks.md` — activation and capture docs.

## Audit (2026-12-24)
- Decision, consequences, and declared files verified against code. Precision fixes: redaction is applied in Rust (adapters + `PhStore`) under `cfg.redact_secrets`, not end-to-end in hook shims; `default_tool_paths` is private; `ph setup <target>` installs hook scripts and merges host config (idempotent, `--dry-run`/`--force`), with `print_hook_setup` only for `--guide`; OpenCode's plugin spawns `ph hook opencode` and is covered by `hook::tests::captures_opencode_plugin_json_payload`.