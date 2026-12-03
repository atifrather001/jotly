# Getting started

Jotly by NexaSecureAI is a local-first notes, tasks and knowledge app. Everything
is stored on your device first; sync is optional.

## First run

1. **Theme** — dark is the default; pick light or *follow system* if you prefer.
2. **Notebook** — name your first notebook (or skip and create one later).
3. **Start** — create the notebook, or jump into Settings → Import to bring in
   existing notes.

No account is required. The app never sends telemetry.

## The window

- **Sidebar** — Home, Notes, Tasks, Search, Trash, Settings, and your notebooks
  with note counts.
- **Note list** — the notes in the current view, pinned notes first.
- **Editor** — title and body. Everything autosaves.
- **Command palette** (`⌘K` / `Ctrl+K`) — jump to a note, notebook, or action.

## Writing

- Markdown shortcuts: `# ` heading, `- ` list, `- [ ] ` task, `> ` quote,
  ```` ``` ```` code, `**bold**`, `*italic*`.
- Wiki-links: type `[[Note title]]` to link notes; the backlinks panel shows
  what links here.
- Pin important notes so they stay at the top of the list.
- Move a note to **Trash**; restore it from there for 30 days.

## Attachments

Drag files onto a note or use **Add file**. Images, PDFs, audio and sketches are
stored content-addressed on disk (deduplicated). PDFs get text extraction; images
can be OCR'd with the OS engine. Audio recordings turn into playable attachments
with a transcript slot.

## Tasks

The **Tasks** view buckets tasks into **Overdue**, **Today** and **Upcoming**.
Tasks are just notes with due dates, so they work offline and sync like notes.
Reminders fire as OS notifications while the app runs (including in the tray).

## Search

Press `⌘K` (or `Ctrl+K`) and start typing. Results appear in under 50 ms on a
10,000-note library. See [search-syntax.md](search-syntax.md) for operators.

## Sync (optional)

Jotly works forever offline. If you want multi-device sync, point the app at your
own server (see [self-hosting.md](../self-hosting.md)) or use the hosted service.
Conflict-free edits use CRDTs; you can choose which notebooks stay offline.

## Security

Lock the library with a passphrase (Settings → Security). Keys are derived with
Argon2id and held in memory only while unlocked. Individual notes can be
encrypted; encrypted notes are excluded from search until unlocked.

## Keyboard shortcuts

Press `?` anywhere to see the full cheat sheet.
