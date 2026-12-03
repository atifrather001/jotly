# ADR 003: SQLite + WAL mode storage

## Status
Accepted

## Context
Local-first storage with FTS5 full-text search, WAL for crash safety, fsync on commit.

## Decision
SQLite via rusqlite (bundled), WAL mode, synchronous=NORMAL, foreign_keys=ON. Attachments stored content-addressed (BLAKE3) on disk, not in DB.

## Consequences
- Single writer task; reads via connection pool.
- FTS5 with unicode61 tokenizer, diacritics removal, prefix indexes.
- Database size overhead ≤ 1.5× raw note text + attachments.
