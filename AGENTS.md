# AGENTS.md — PH Project Guidelines

## Overview

`ph` is a pure-Rust (`edition = "2021"`), single-binary local-first CLI and MCP stdio server for AI coding history and project memories.

- **Storage**: `redb` embedded ACID database (`~/.ph/ph.redb`, override via `PH_DB` or `PH_HOME`). No SQLite or C dependencies.
- **Configuration**: `~/.ph/config.json` (mode `0600`) managed via `src/config.rs`, `ph setup`, `ph config` / `ph settings`, `ph version`.
- **Optional Sapiens**: `sapiens_enabled` (`bool`, default `false`) + `sapiens_url` / `sapiens_scope` / `sapiens_token` (`src/sapiens.rs`). Local-first operation always works when Sapiens is off or unreachable.

## Source Layout

```text
src/
  main.rs      CLI dispatch (`clap`) & commands
  config.rs    PhConfig load/save, env overrides, `ph version`
  setup.rs     Interactive setup wizard & hook integration guide
  db.rs        `PhStore` (`redb`), `capture_hash` dedup, BM25 + RRF search, memories
  ai.rs        OpenAI-compatible client (`/models`, `/chat/completions`, `/embeddings`)
  hook.rs      Native hook payload capture & secret redaction
  importer.rs  History backfill (`claude`, `codex`, `gemini`, `agy`, `opencode`) & `wrap`
  sapiens.rs   Optional Sapiens HTTP client (`rustls`)
  context.rs   Bounded project context builder
  mcp.rs       5-tool JSON-RPC 2.0 MCP stdio server
tests/
  e2e.rs       End-to-end binary integration tests
```

## Commands

```sh
make fmt      # cargo fmt --check
make lint     # cargo clippy --all-targets -- -D warnings
make test     # cargo test
make build    # cargo build --release
make install  # build + cargo install --path . --force
```
