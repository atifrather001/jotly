# Phase 2 Plan: Search

## Scope
FTS5 indexing, query syntax (notebook:, tag:, -tag:, intitle:, created:/updated: absolute/relative, todo:true|false, has:attachment|image|pdf|audio|task, source:web, quoted phrases, OR, - negation, prefix *), filters UI that builds the same query, saved searches, command palette, ranking (BM25 with title/tag boosts, recency boost).

## Files / crates touched
- `crates/jotly-search/src/lib.rs` — query parser (done in Phase 0), FTS5 integration, BM25 ranking
- `crates/jotly-store/src/lib.rs` — search with FTS5 MATCH + filters (title/tag boosts, recency)
- `apps/desktop/src-tauri/src/commands.rs` — search_notes command with full query syntax
- `apps/desktop/src/` — instant search box, filters UI, saved searches, command palette
- `docs/plans/phase-2.md` — this file
- `CHANGELOG.md` — phase entry

## Risks
- FTS5 query syntax escaping (user input with special chars).
- Ranking must combine BM25 + title/tag boosts + recency in SQL.
- 50 query-syntax test cases must all pass.

## Acceptance criteria
- Search budgets pass on reference library: first results ≤ 50ms, p95 ≤ 100ms on 10k notes.
- 50 query-syntax test cases pass.
- Filters UI builds the same query as manual syntax.
