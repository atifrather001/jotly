# Phase 7 Plan: Sync server

## Scope
Sync server (axum + PostgreSQL + S3), accounts, devices, CRDT/HLC sync,
attachment chunked upload, selective sync, offline queue, optional E2EE
notebooks, docker compose.

## Files / crates touched
- `crates/jotly-sync/src/crdt.rs` — `NoteDoc` (Yjs via `yrs`) with
  `local_edit`, `state_vector`, `encode_update`, `apply_update`, `text`.
- `crates/jotly-sync/src/client.rs` — `SyncClient` with an offline queue,
  exponential backoff retry, push/pull, and selective-sync notebook filter.
- `crates/jotly-sync/src/protocol.rs` — wire types for push/pull/delta.
- `apps/server/src/lib.rs` + `main.rs` — axum routes: `/health`,
  `/auth/register`, `/auth/login`, `/devices`, `/sync/push`, `/sync/pull`,
  `/attachments/:hash/chunks/:index`, `/notebooks/:id/selective`.
- `apps/server/src/store.rs` — `ServerStore` trait + `MemoryStore` (tests) and
  `PgStore` (sqlx, behind the default build with env-gated connection).
- `apps/server/src/s3.rs` — S3-compatible blob adapter (content-addressed).
- `docker-compose.yml`, `apps/server/Dockerfile` — server + Postgres + MinIO.
- `docs/plans/phase-7.md`, `docs/self-hosting.md`.
- `CHANGELOG.md` — phase entry.

## Design
- Bodies sync as Yjs updates (binary); metadata uses HLC last-writer-wins.
- The client keeps an **offline queue** of pending updates; on reconnect it
  flushes with exponential backoff and never blocks the UI.
- **Selective sync**: notebooks not selected for offline are fetched on open.
- **E2EE notebooks**: server stores ciphertext blobs for those notes and never
  applies CRDT merges server-side.
- Attachments upload in resumable chunks keyed by content hash; the server
  dedupes by hash.

## Risks
- Postgres is unavailable in this environment; the server's logic is exercised
  against `MemoryStore` so routes and sync semantics are tested hermetically.
- Real Yjs interoperability: `yrs` is the Rust port used by the app's editor
  binding, so updates are wire-compatible.

## Acceptance criteria
- Property test: 3 clients making random concurrent offline edits converge to
  identical state.
- 10k-note initial sync completes and resumes after a simulated network cut.
- No UI jank during sync (async queue; the client never blocks).
