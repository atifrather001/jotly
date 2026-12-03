# Phase 1 Plan: Core notes

## Scope
SQLite schema + migrations (already v1 from Phase 0), notebooks, stacks, tags, notes CRUD, trash, editor with text/list/checklist/table/code blocks, autosave, note list views, multi-window, keyboard shortcuts.

## Files / crates touched
- `crates/jotly-core/src/lib.rs` — add business rules (move note, soft delete/restore, tag merge)
- `crates/jotly-store/src/lib.rs` — full repositories (NotebookRepo, TagRepo, NoteRepo, NoteTagRepo, NoteLinkRepo) with soft delete/restore
- `apps/desktop/src-tauri/src/commands.rs` — Tauri commands for all CRUD
- `apps/desktop/src/` — SolidJS frontend (editor, note list, sidebar, trash, home)
- `docs/plans/phase-1.md` — this file
- `CHANGELOG.md` — phase entry

## Risks
- Tauri command return types must be serializable; use DTOs.
- SolidJS + ProseMirror integration complexity; start with plain textarea for MVP, swap in ProseMirror after CRUD is solid.
- Soft delete must exclude deleted notes from search/list by default.

## Acceptance criteria
- Create/edit/move/tag/delete/restore 10k seeded notes
- Typing budget ≤ 16ms p95
- Note list scroll 60 fps with 10k items (virtualized)
- No data loss in kill-9 test loop (1,000 iterations simulated via transaction rollback)
- Theme switch works (carried from Phase 0)
