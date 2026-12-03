# Architecture

## Overview

Jotly is a single-writer, event-driven, local-first desktop app. All data access, search, sync, crypto, import/export and OCR orchestration live in Rust crates. The UI (SolidJS) never touches the database directly; it calls typed Tauri commands.

## Crate responsibilities

| Crate | Responsibility |
|-------|----------------|
| jotly-core | Domain model (Notebook, Note, Tag, Task, Attachment, etc.), command types, business rules |
| jotly-store | SQLite schema, versioned forward-only migrations, repositories |
| jotly-search | FTS5 indexing, query parser, BM25 ranking |
| jotly-sync | CRDT (Yjs/yrs) + HLC sync protocol, client + shared types |
| jotly-crypto | Key management (Argon2id, XChaCha20-Poly1305), OS keychain |
| jotly-ocr | Platform OCR adapters (macOS Vision, Windows.Media.Ocr) |
| jotly-import | .enex, Markdown, HTML, plain text, media folder importers |
| jotly-export | Markdown, HTML, PDF, .enex, JSON exporters |

## Data flow

```
UI event  -> Tauri command  -> jotly-core (single writer task)
                                        -> jotly-store (SQLite WAL)
                                        -> jotly-search (FTS5)
                                        -> events (NoteChanged, SyncStatus, IndexProgress)
                                        -> UI (event-driven, no polling)
```

## Sync architecture

Note bodies are Yjs CRDTs. Metadata uses last-writer-wins per field with hybrid logical clocks. Sync server (axum + PostgreSQL + S3-compatible storage) exchanges delta updates over WebSocket/REST. Selective sync, offline queue, optional end-to-end encrypted notebooks.

## Security

- Per-note encryption (Argon2id + XChaCha20-Poly1305), keys in OS keychain.
- Optional library encryption at rest (SQLCipher).
- CSP locked down, no remote code, no eval.
- Sanitized HTML on paste/import.
- Signed auto-updates.

See `docs/security.md` for the threat model.

## Packaging

macOS: Developer ID, hardened runtime, notarized .dmg. Windows: Authenticode, .msi (WiX) + .exe (NSIS), WebView2 Evergreen bootstrapper.
