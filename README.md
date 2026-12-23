# ph — Prompt History & Project Memory CLI

Pure-Rust, local-first CLI and MCP stdio server for capturing AI coding interactions, searching them with BM25 and hybrid vector ranking, and recalling durable project context with optional remote Sapiens memory sync.

## Highlights

- **Single pure-Rust binary**: zero Node.js, zero SQLite/C extensions (`redb` ACID embedded database at `~/.ph/ph.redb` + `rustls`).
- **Fast native hooks**: `ph hook <claude|codex|gemini|agy|opencode>` captures interactions with SHA-256 `capture_hash` deduplication and automatic secret redaction.
- **Backfill & wrapper**: `ph import <tool|all>` imports existing local transcripts; `ph wrap <tool> [args...]` (or `ph <tool> ...`) wraps interactive AI CLIs with inherited TTY stdio.
- **Full-text & semantic search**: in-DB inverted index with BM25 scoring (`ph search`), plus optional local embeddings (`ph embed-all`) and Reciprocal Rank Fusion (`ph search --semantic`).
- **LLM analysis & models**: `ph models` and `ph analyze <id> [--save]` work with OpenAI-compatible endpoints (Ollama, OpenRouter, OpenAI, Gemini, or custom URLs).
- **Optional Sapiens remote hub**: toggleable via `ph sapiens on|off`; supports `ph sapiens facts|fact-set|fact-del` for deterministic canonical facts, `ph memory add|sync|retry`, `ph remote push|status` (for curated starred interactions + pending memories), and `ph context` (with verified canonical facts first).
- **MCP stdio server**: `ph mcp` exposes 5 JSON-RPC 2.0 tools (`search_history`, `get_interaction`, `get_project_context`, `search_memories`, `save_memory`).

## Installation

```sh
make install
```

Or build a release tarball (`dist/ph-vX.Y.Z-<os>-<arch>.tar.gz` + `.sha256`):

```sh
make package
```

## Quick Start

```sh
ph setup              # Interactive wizard (~/.ph/config.json, mode 0600)
ph setup all          # Print hook setup paths for supported AI CLIs
ph version            # Show version, DB path, model @ endpoint, and Sapiens status
ph search <query>     # BM25 search in the current project (use --all globally)
ph show <id> --full   # Inspect prompt & response
ph context [query]    # Combined local memories, Sapiens memories, and interactions
ph status             # Database and sync counts
ph doctor             # Verify redb store and optional Sapiens connectivity
```

## Documentation

- [Architecture Overview](docs/ARCHITECTURE.md)
- [Hook Integrations](docs/hooks.md)
- [User Manual](docs/ph-manual.md)

## Development & Release

```sh
make fmt              # cargo fmt --check
make lint             # cargo clippy --all-targets -- -D warnings
make test             # Run unit + E2E tests
make release-patch    # Lint + test + SemVer bump, commit & tag
make release-minor    # Lint + test + minor SemVer release
make release-major    # Lint + test + major SemVer release
```
