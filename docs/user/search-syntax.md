# Search syntax

Jotly's search is FTS5-backed with a small query language. Type it into the
command palette or the Search view.

## Operators

| Operator | Meaning | Example |
|----------|---------|---------|
| `notebook:` | Restrict to a notebook | `notebook:Work` |
| `tag:` | Has a tag | `tag:urgent` |
| `-tag:` | Does not have a tag | `-tag:archived` |
| `intitle:` | Title contains | `intitle:roadmap` |
| `updated:` | Updated within / on / before a date | `updated:-7d` |
| `created:` | Created within / on / before a date | `created:2026-01-01` |
| `has:` | Has an attachment type | `has:pdf`, `has:image`, `has:audio` |
| `is:` | Status filter | `is:pinned`, `is:encrypted`, `is:trashed` |
| `"..."` | Exact phrase | `"design review"` |
| `-word` | Exclude a word | `-screenshot` |
| `prefix*` | Prefix match | `proj*` |

## Dates

- Relative: `-7d`, `-2w`, `-3m`, `-1y` (within the last N units).
- Absolute: `2026-03-01` (on that date) or `2026-03-01..2026-04-01` (range).
- `updated:today`, `updated:yesterday`.

## Ranking

Results are ranked by a BM25-style score with boosts for title matches and
recently updated notes. Pinned notes get a small extra boost.

## Examples

```
notebook:Work tag:urgent updated:-7d
"quarterly plan" -tag:draft
intitle:roadmap has:pdf
is:pinned created:2026-01-01..2026-03-31
```

## Performance

First results target ≤ 50 ms (p95 ≤ 100 ms) on a 10,000-note / 1 GB library on
an M1 MacBook Air. The search crate is benchmarked in CI (`cargo bench`).
