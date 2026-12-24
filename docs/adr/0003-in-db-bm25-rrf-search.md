# ADR-0003: In-DB BM25 inverted index with optional embeddings and RRF hybrid search

## Status
Accepted

## Date
2025-01-01

## Context
`ph` must offer fast, relevant recall over captured interactions and memories
without depending on an external search service. The store is a single local
`redb` database (see ADR-0001), so full-text search and semantic search must
live inside that same database to keep the binary self-contained and offline.

## Decision
- Maintain an in-database inverted token index (`TOKEN_INDEX_TABLE` in `src/db.rs`) mapping tokens to interaction IDs, kept in sync by `PhStore::record_interaction` using `tokenize` (ASCII alphanumeric/`_`/`-`, tokens ≥ 2 chars, lowercased).
- Rank text results with a hand-rolled BM25 implementation (`PhStore::search_interactions`): IDF `((N - df + 0.5) / (df + 0.5) + 1).ln().max(0.1)` over the token index, k1 = 1.2, b = 0.75, average document length 120 tokens; ties broken by newest ID first. Empty query tokens fall back to `list_recent`.
- Support optional semantic search: embeddings are computed via `ai::fetch_embedding` (`llm_embed_model` / `PhConfig::embed_model`, falling back to `cfg.model`) and stored per interaction in `EMBEDDINGS_TABLE` as JSON `Vec<f32>`; `ph embed-all` (`Commands::EmbedAll`) backfills up to `--limit` recent interactions missing embeddings, and `ph search --semantic` embeds the query at search time.
- Combine both result lists with Reciprocal Rank Fusion (k = 60) in `PhStore::search_hybrid` using `cosine_similarity`; when no query vector is available, results fall back to pure BM25 text search.
- Memory search (`PhStore::search_memories`) is a separate token hit-count scorer over up to 1000 non-forgotten `MemoryRecord`s (not BM25); exclusion of `sensitive`/`personal` records is performed in `context::build_project_context`.

## Consequences
- Positive: no external search engine to run or sync; search works fully offline; hybrid ranking improves recall for paraphrased queries while degrading gracefully to BM25-only.
- Negative: embeddings require an LLM endpoint and cost API calls; the inverted index adds write overhead and storage; BM25 parameters are heuristic rather than tuned per corpus.
- Neutral: the token index and embeddings tables are internal implementation details; the public `PhStore` search API stays stable if ranking changes.

## Scope/Files (decision → code symbols)
- `src/db.rs` — `TOKEN_INDEX_TABLE`, `EMBEDDINGS_TABLE`, `tokenize`, `cosine_similarity`, `record_interaction`, `search_interactions`, `search_memories`, `search_hybrid`, `store_embedding`, `has_embedding`.
- `src/ai.rs` — `fetch_embedding`, `resolve_api_key`.
- `src/main.rs` — `Commands::EmbedAll` (`ph embed-all`), `Commands::Search { semantic }`, `Commands::Config` (`llm_embed_model`).
- `src/config.rs` — `PhConfig::embed_model`.
- `src/context.rs` — `build_project_context` (sensitive/personal memory filter).

## Audit (2026-12-24) — drift resolved in this document
- Previous draft named a `embed` CLI command; the actual subcommand is `ph embed-all` (`Commands::EmbedAll`).
- Previous draft claimed `search_memories` uses the same BM25 scoring; it uses token-overlap count ranking, while `build_project_context` applies the sensitivity/scope filter.