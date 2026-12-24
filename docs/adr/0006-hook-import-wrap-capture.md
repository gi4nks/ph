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
`PhStore::record_interaction` pipeline (SHA-256 dedup via `compute_capture_hash`;
callers apply `redact_secrets` when `cfg.redact_secrets` is enabled, per
ADR-0002):

1. **Hook adapter** (`src/hook.rs::run_hook`, `ph hook <tool>`): reads a JSON payload
   from stdin (when not a TTY) or CLI flags (`--prompt`, `--response`,
   `--cwd`/`--workdir`), tolerating multiple field names (`prompt`/`user_prompt`/`input`,
   `response`/`assistant_message`/`output`, `cwd`/`workdir`, `session_id`/`sessionId`);
   derives the project name from the working directory via `project_name_from_cwd`
   and skips storage when both prompt and response are empty.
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
   redacted when `redact_secrets` is enabled) and propagates the child exit
   code.

`ph setup [tool]` (`run_setup` → `print_hook_setup`) guides users in wiring hooks
for each supported CLI (`claude`, `codex`, `gemini`, `agy`, `opencode`, `all`).

## Consequences
- Positive: one capture path with shared dedup/redaction means every source produces consistent, safe records; unknown tools are still capturable via wrap.
- Negative: import parsers are coupled to each CLI's on-disk log formats and may need updates as those formats evolve.
- Neutral: wrap captures only the invocation and exit code (not full transcripts) since stdio is inherited.

## Scope/Files (decision → code symbols)
- `src/hook.rs` — `run_hook`, `project_name_from_cwd`.
- `src/importer.rs` — `import_tool`, `wrap_tool`, `parse_jsonl_turns`, `parse_single_json_turn`, `default_tool_paths` (private), `ImportStats`, `collect_files`.
- `src/db.rs` — `PhStore::record_interaction`, `compute_capture_hash`, `redact_secrets`.
- `src/setup.rs` — `run_setup`, `run_setup_with_io`, `print_hook_setup`.
- `src/main.rs` — `Commands::Hook` / `Commands::Import` / `Commands::Wrap` / `Commands::Setup` / `Commands::External`.
- `hooks/*/ph-hook.sh`, `hooks/opencode/install.sh`, `hooks/opencode/ph-plugin.ts` — shipped hook entry points.

## Audit (2026-12-24)
- Decision, consequences, and declared files verified against code; no drift in adapters. Precision fixes above: redaction is performed by adapters (not by `record_interaction`), `default_tool_paths` is private, and `ph setup <target>` prints hook guidance via `print_hook_setup` without writing hook files.