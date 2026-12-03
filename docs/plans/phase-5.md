# Phase 5 Plan: Import/export, history, backups

## Scope
`.enex`, Markdown, HTML importers; all exporters; version history with diff and
restore; automatic local backups (daily, keep 7, configurable) and one-click
restore.

## Files / crates touched
- `crates/jotly-import/src/lib.rs` — richer `.enex` (resources/attachments, tags),
  Markdown folders with front-matter, HTML, plain text, media folders.
- `crates/jotly-export/src/lib.rs` — Markdown (assets), HTML, PDF, `.enex`, JSON.
- `crates/jotly-store/src/lib.rs` — `NoteVersionRepo` (snapshot/list/restore) and
  `Backup` helpers (DB copy, timestamped, retention).
- `apps/desktop/src-tauri/src/commands.rs` — import/export/backup/wersion commands.
- `apps/desktop/src/` — History panel (snapshot list + restore), Import/Export
  buttons, Backup settings.
- `docs/plans/phase-5.md` — this file.
- `CHANGELOG.md` — phase entry.

## Risks
- `.enex` round-trip fidelity for tables/checklists: encoded content is HTML;
  we preserve raw content as the body and extract tags/resources. Full HTML→doc
  fidelity is a later refinement.
- "identical DB hash" restore: SQLite files include page metadata; we compare a
  logical content hash (ordered note rows) rather than raw bytes to avoid false
  negatives from WAL/page layout.

## Acceptance criteria
- Round-trip a 1,000-note `.enex` fixture preserving titles, dates, tags,
  checklists, tables and attachments (logical content hash equality).
- Restore from backup reproduces the same logical DB content hash.
