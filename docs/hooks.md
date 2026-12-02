# Hook Integrations

`ph` captures AI coding interactions locally without `jq` or Node.js dependencies by delegating native CLI hooks directly to `ph hook <tool>`.

## Supported Tools

- `claude` — `hooks/claude/ph-hook.sh`
- `codex` — `hooks/codex/ph-hook.sh`
- `gemini` — `hooks/gemini/ph-hook.sh`
- `agy` — `hooks/agy/ph-hook.sh`
- `opencode` — `hooks/opencode/install.sh` (`hooks/opencode/ph-plugin.ts`)

Run `ph setup all` (or `ph setup <tool>`) to view hook entry points for your environment.

## How `ph hook <tool>` Works

1. Reads the JSON payload from `stdin` (or `--prompt` / `--response` / `--cwd` / `--workdir` flags).
2. Extracts `prompt`, `response` (`assistant_message` / `output`), `cwd`, and `session_id`.
3. Redacts detected secret prefixes (`sk-`, `ghp_`, `glpat-`, `xoxb-`, `AIza`) when `redactSecrets` is enabled.
4. Computes a SHA-256 `capture_hash` over `(tool, workdir, prompt, response)` and inserts deduplicated records into `~/.ph/ph.redb`.

## Backfilling Existing History

To import historical session logs already on disk:

```sh
ph import claude
ph import codex --dry-run
ph import all
```

You can also pass `--path <file_or_dir>` to import a specific transcript file.
