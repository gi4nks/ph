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
`PhStore::record_interaction` pipeline (SHA-256 dedup + secret redaction per
ADR-0002):

1. **Hook adapter** (`src/hook.rs`, `ph hook <tool>`): reads a JSON payload
   from stdin (when not a TTY) or CLI flags (`--prompt`, `--response`,
   `--cwd`), tolerating multiple field names (`prompt`/`user_prompt`/`input`,
   `cwd`/`workdir`), and derives the project name from the working directory
   via `project_name_from_cwd`.
2. **Import adapter** (`src/importer.rs`, `ph import <tool>`): scans
   per-tool default history locations (`default_tool_paths`, e.g.
   `~/.claude/projects` JSONL, `~/.codex/sessions`, `~/.gemini/tmp`,
   `~/.gemini/antigravity-cli/brain`, `~/.local/share/opencode/storage`) or a
   user-supplied `--path`, parses turns (`parse_jsonl_turns`), and inserts
   with dedup, reporting `ImportStats` (files scanned, records found,
   inserted, duplicates); supports `--dry-run`.
3. **Wrap adapter** (`src/importer.rs::wrap_tool`, `ph wrap <tool> [args...]`
   plus an `external_subcommand` fallback in `src/main.rs`): spawns the
   target CLI with inherited stdio, then records the invocation (prompt from
   args or an interactive-session placeholder, response as `exit_code=N`,
   redacted when `redact_secrets` is enabled) and propagates the child exit
   code.

`ph setup [tool]` guides users in wiring hooks for each supported CLI.

## Consequences
- Positive: one capture path with shared dedup/redaction means every source produces consistent, safe records; unknown tools are still capturable via wrap.
- Negative: import parsers are coupled to each CLI's on-disk log formats and may need updates as those formats evolve.
- Neutral: wrap captures only the invocation and exit code (not full transcripts) since stdio is inherited.

## Scope/Files
- `src/hook.rs` (`run_hook`, `project_name_from_cwd`)
- `src/importer.rs` (`import_tool`, `wrap_tool`, `parse_jsonl_turns`, `default_tool_paths`, `ImportStats`)
- `src/setup.rs` (hook setup guidance)
- `src/main.rs` (`Hook`, `Import`, `Wrap`, `Setup` subcommands, external subcommand fallback)