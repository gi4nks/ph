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
- Maintain an in-database inverted token index (`TOKEN_INDEX_TABLE` in `src/db.rs`) mapping tokens to interaction IDs, kept in sync as interactions are stored.
- Rank text results with a hand-rolled BM25 implementation (`search_interactions`): tokenizer + IDF over the token index, with k1 = 1.2, b = 0.75, and an average document length of 120 tokens; ties broken by newest ID first.
- Support optional semantic search: embeddings are computed via `ai::fetch_embedding` (configurable `llm_embed_model`) and stored per interaction in `EMBEDDINGS_TABLE` as JSON `Vec<f32>`; the `embed` CLI command backfills missing embeddings.
- Combine both result lists with Reciprocal Rank Fusion (k = 60) in `search_hybrid`; when no query vector is available, results fall back to pure BM25 text search.
- Memory search (`search_memories`) uses the same local scoring approach so context assembly can filter out sensitive/personal records.

## Consequences
- Positive: no external search engine to run or sync; search works fully offline; hybrid ranking improves recall for paraphrased queries while degrading gracefully to BM25-only.
- Negative: embeddings require an LLM endpoint and cost API calls; the inverted index adds write overhead and storage; BM25 parameters are heuristic rather than tuned per corpus.
- Neutral: the token index and embeddings tables are internal implementation details; the public `PhStore` search API stays stable if ranking changes.

## Scope/Files
- `src/db.rs` (`search_interactions`, `search_memories`, `search_hybrid`, `store_embedding`, `has_embedding`, token index maintenance)
- `src/ai.rs` (`fetch_embedding`)
- `src/main.rs` (`embed` backfill command, hybrid search wiring)
- `src/config.rs` (`embed_model`)