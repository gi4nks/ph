# Hook Integrations

`ph` is a pure-Rust binary that captures AI coding interactions locally without `jq`, SQLite, or a Node.js/TypeScript runtime of its own: every native CLI hook delegates directly to `ph hook <tool>`. OpenCode loads a small shipped shim via its own plugin runtime; installing it requires no `npm`, `tsc`, or separate Node/TS toolchain.

## Supported Tools

- `claude` — `hooks/claude/ph-hook.sh`
- `codex` — `hooks/codex/ph-hook.sh`
- `gemini` — `hooks/gemini/ph-hook.sh`
- `agy` — `hooks/agy/ph-hook.sh`
- `opencode` — `hooks/opencode/install.sh` installs the bundled shim `hooks/opencode/ph-plugin.ts` directly (or fetches it from upstream via `curl` if the local shim is absent), with `--global` (default, `~/.config/opencode/plugins/ph-plugin.ts`) or `--project` (`.opencode/plugins/ph-plugin.ts`).

Run `ph setup all` (or `ph setup <tool>`) to view hook entry points for your environment.

## How `ph hook <tool>` Works

1. Reads the JSON payload from `stdin` (or `--prompt` / `--response` / `--cwd` / `--workdir` flags).
2. Extracts `prompt`, `response` (`assistant_message` / `output`), `cwd`, and `session_id`.
3. Redacts detected secret prefixes (`sk-`, `ghp_`, `glpat-`, `xoxb-`, `AIza`) when `redact_secrets` is enabled.
4. Computes a SHA-256 `capture_hash` over `(tool, workdir, prompt, response)` and inserts deduplicated records into `~/.ph/ph.redb`.

### OpenCode capture

The shipped shim calls `spawn('ph', ['hook', 'opencode'], ...)` and writes a JSON payload on stdin with `tool`, `prompt`, `response`, `workdir`, and `metadata` (stringified `{source: "plugin", agent?, model?}`). `ph hook opencode` reads that stdin JSON, applies store-boundary redaction, and records the interaction in `~/.ph/ph.redb`. Set `PH_DEBUG=1` to surface hook spawn/exit errors on stderr; without it, capture runs detached and fire-and-forget. `ph` must be on `PATH` for the shim to spawn it.

## Backfilling Existing History

To import historical session logs already on disk:

```sh
ph import claude
ph import codex --dry-run
ph import all
```

You can also pass `--path <file_or_dir>` to import a specific transcript file.
