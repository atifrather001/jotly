# Phase 4 Plan: Tasks, reminders, templates, capture

## Scope
Tasks model and views, RRULE repeats, native notifications from the tray/menu-bar
agent, templates, quick-capture hotkey, screenshot capture, home dashboard, note
links + backlinks.

## Files / crates touched
- `crates/jotly-core/src/rrule.rs` — minimal RFC 5545 RRULE parser + next-occurrence
  (DAILY/WEEKLY/MONTHLY patch for MVP).
- `crates/jotly-core/src/template.rs` — template variable substitution
  (`{{date}}`, `{{time}}`, `{{title}}`, `{{cursor}}`) + 20 built-in templates.
- `crates/jotly-store/src/lib.rs` — `TaskRepo`, `ReminderRepo`, `TemplateRepo`,
  plus FTS-indexed OCR table is already in place.
- `crates/jotly-store/src/lib.rs` — note-link sync from `[[Title]]` tokens.
- `apps/desktop/src-tauri/src/` — command layer, reminder scheduler thread
  (fires notifications via tauri-plugin-notification), tray menu, quick-capture.
- `apps/desktop/src/` — Tasks view (Today/Upcoming/Overdue/by notebook),
  Templates picker, Home dashboard widgets, capture window.
- `docs/plans/phase-4.md` — this file.
- `CHANGELOG.md` — phase entry.

## Risks
- Notification scheduling with the main window closed requires a background
  thread + tray; the scheduler is a dedicated thread with a 1s tick (event-
  driven coalescing would require a timer wheel; acceptable for reminders).
- Tray agent memory ≤ 20 MB — the Rust binary is small; webview stays closed
  when only the tray is alive.
- RRULE: implement DAILY/WEEKLY/MONTHLY + INTERVAL + COUNT/UNTIL for MVP;
  document BYDAY etc. as future work.

## Acceptance criteria
- A reminder fires with the main window closed (scheduler + notification plugin).
- Tray agent ≤ 20 MB (no webview when tray-only).
- Templates render variables and can be saved from a note.
- `[[Title]]` links create `note_links` and backlinks are queryable.
