# Jotly 0.14.0 — feature test checklist

Work through each line and tick it when it behaves as described. If something
fails, note the section number (for example "4.3"), what you did and what you
saw, plus a screenshot if you can.

Tip: Settings → About Jotly → Copy version info, and paste it into any bug
report.

## 1. First launch and app basics

- [ ] 1.1 First launch shows the welcome screens; Next and Back move between steps, and the theme you pick is kept.
- [ ] 1.2 The NexaSecureAI logo shows in the taskbar, the window title bar, the sidebar and the system tray.
- [ ] 1.3 Clicking the sidebar logo opens About Jotly: version 0.14.0, "An App by NexaSecure Cloud and AI", and your Windows version in the info box.
- [ ] 1.4 About → Copy version info puts the info box text on the clipboard.
- [ ] 1.5 About → GitHub and Report issue open the browser on the Jotly repository.
- [ ] 1.6 About → Licenses shows the open-source license list; Back returns.
- [ ] 1.7 The sun/moon button switches light and dark themes, and the choice survives a restart.
- [ ] 1.8 Closing the window and reopening the app keeps everything you typed.

## 2. Notes

- [ ] 2.1 New note (button or Ctrl+N) puts the cursor in the title.
- [ ] 2.2 Typing in the title and body saves automatically ("Saved" appears).
- [ ] 2.3 The note list updates the title and preview as you type.
- [ ] 2.4 Sort the note list by Updated, Created and Title.
- [ ] 2.5 Find in notes (box above the list) filters the list.
- [ ] 2.6 Star a note; it appears under Shortcuts and on Home.
- [ ] 2.7 ••• → Duplicate makes a copy with the same text and tags.
- [ ] 2.8 ••• → Move to trash removes it from the list.

## 3. Editor formatting

- [ ] 3.1 Toolbar: bold, italic, underline, strike, highlight, inline code, link.
- [ ] 3.2 Text style menu: Normal text, Heading 1–3.
- [ ] 3.3 Bullet list, numbered list, checklist (tick boxes work).
- [ ] 3.4 Quote, code block, horizontal line, align left/center.
- [ ] 3.5 Insert a table; add text in the cells.
- [ ] 3.6 Insert an image (under 4 MB); larger images show a warning.
- [ ] 3.7 Undo and redo (toolbar and Ctrl+Z / Ctrl+Shift+Z).
- [ ] 3.8 Markdown shortcuts while typing: `# ` heading, `- ` bullet, `1. ` numbered, `[ ] ` checklist, `> ` quote, ` ``` ` code block.
- [ ] 3.9 Paste Markdown text from Notepad or a website: it becomes headings, lists, checklists and tables.

## 4. Tags and hashtags

- [ ] 4.1 Add tag (under the title) adds a tag; it appears in the sidebar with a count.
- [ ] 4.2 On the first line under the title, type `#work #ideas` and press Enter: both become tags and are highlighted.
- [ ] 4.3 A `#word` further down the note stays normal text (no tag, no highlight).
- [ ] 4.4 Nested tags such as `#home/kitchen` work.
- [ ] 4.5 Click × on a tag chip: the tag leaves the note, its `#word` is removed from the text, and if no other note uses it, it disappears from the sidebar.
- [ ] 4.6 Delete the `#word` from the first line: its tag is removed when you click out of the note.
- [ ] 4.7 Settings → Hashtags: "Anywhere in the note" tags every `#word`; "Never" turns hashtags off.
- [ ] 4.8 Sidebar: click a tag to filter notes; rename and delete a tag.
- [ ] 4.9 Filter tags (search box in the tag list).

## 5. Notebooks

- [ ] 5.1 Create, rename and delete a notebook from the sidebar.
- [ ] 5.2 Move a note to a notebook (notebook menu above the editor).
- [ ] 5.3 Click a notebook to see only its notes; counts are right.
- [ ] 5.4 Deleting a notebook moves its notes to Trash.
- [ ] 5.5 Ctrl+1…9 jumps to notebooks in order.

## 6. Search

- [ ] 6.1 Ctrl+K opens the command palette; type to find notes and commands.
- [ ] 6.2 Search view finds words in titles and bodies.
- [ ] 6.3 Search syntax: `tag:work`, `-tag:old`, `notebook:Work`, `intitle:plan`, `updated:-7d`, `has:pdf`, `is:pinned`, `"exact phrase"`, `-word`, `proj*` (see docs/user/search-syntax.md).
- [ ] 6.4 Save a search; it appears in the sidebar and can be deleted.
- [ ] 6.5 Text inside attached PDFs and OCR'd images is found.

## 7. Tasks

- [ ] 7.1 Tasks view: add a task with a due date and priority.
- [ ] 7.2 Filters: All open, Today, Upcoming, Overdue, No date, Completed.
- [ ] 7.3 Tick a task done; untick it; delete it.
- [ ] 7.4 A reminder shows a Windows notification at its time (app open or in the tray).

## 8. Attachments and media

- [ ] 8.1 Attachments (paperclip): add a file; it lists with name and size.
- [ ] 8.2 Add a PDF: its text becomes searchable.
- [ ] 8.3 Add an image and press Run OCR: its text becomes searchable.
- [ ] 8.4 Record audio into a note.
- [ ] 8.5 Draw a sketch and save it to the note.

## 9. History and trash

- [ ] 9.1 Version history (clock icon) lists earlier versions; Restore brings one back.
- [ ] 9.2 Trash lists deleted notes; Restore puts a note back where it was.
- [ ] 9.3 Delete forever on one note; Empty trash removes all.
- [ ] 9.4 Tags used only by notes you delete forever disappear from the sidebar.

## 10. Security

- [ ] 10.1 Settings → Security: set a passphrase (6+ characters).
- [ ] 10.2 ••• → Encrypt note: the body is hidden behind a lock.
- [ ] 10.3 Lock the library; a wrong passphrase is rejected; the right one unlocks.
- [ ] 10.4 ••• → Decrypt note restores the text.
- [ ] 10.5 App lock on start (opt-in) asks for the passphrase at launch.
- [ ] 10.6 Auto-lock after N minutes of no activity; "Never" disables it.

## 11. Import and export

- [ ] 11.1 Import from .enex file (an Evernote export): notes, tags and notebooks come in.
- [ ] 11.2 Import Markdown files (.md): titles, front-matter tags and #hashtags come in.
- [ ] 11.3 Import Markdown folder: each subfolder becomes a notebook.
- [ ] 11.4 ••• → Export one note as PDF, Markdown, HTML, Evernote (.enex) and plain text; files appear in Downloads\Jotly.
- [ ] 11.5 Settings → Export all notes (.enex) and Export JSON backup.

## 12. Backups

- [ ] 12.1 Settings → Backups → Create backup adds a row (local copy on this PC).
- [ ] 12.2 Cloud backup: Use OneDrive (or iCloud Drive, Google Drive, Dropbox, or a typed path) → Back up now.
- [ ] 12.3 The `Jotly Backup` folder in OneDrive contains `jotly-library.db`, `history\` and `Markdown\`.
- [ ] 12.4 Interval (5/15/30 minutes, 1/2/6/10/24 hours) backs up on its own after you edit a note; the interval counts from the last backup even if Jotly was closed in between.
- [ ] 12.4a Quitting Jotly (tray → Quit) backs up any changes since the last backup.
- [ ] 12.5 Restore a snapshot brings back notes deleted since then; a `pre-restore` copy is saved first.
- [ ] 12.6 A wrong folder path shows a clear error.
- [ ] 12.7 Second computer: install Jotly, choose the same OneDrive folder. Settings shows "<other computer> saved newer notes…" with Restore latest; after restoring, all notes and notebooks appear.
- [ ] 12.8 While another computer's newer notes haven't been restored, automatic backups from this computer are skipped; Back up now asks before replacing them.
- [ ] 12.9 Opening Jotly when the other computer has backed up since shows a "Newer notes from …" message with Review.
- [ ] 12.10 The New notebook dialog explains where notebooks are saved.

## 13. Sharing and comments

These need the optional sync server (docs/self-hosting.md); without it, expect
errors or local-only behaviour.

- [ ] 13.1 Share → Create link, Invite (view / comment / edit), Revoke.
- [ ] 13.2 Comments panel: add, reply and resolve comments.
- [ ] 13.3 Presence shows who is viewing the note.

## 14. AI assistant (optional, off by default)

- [ ] 14.1 Settings → AI assistant: enable it and point it at a local model (for example Ollama at http://localhost:11434/v1).
- [ ] 14.2 In a note, AI panel: Summarize, Suggest tags (Apply adds them), Extract action items (Apply creates tasks).
- [ ] 14.3 With AI turned off, no note text is sent anywhere.

## 15. Home and shortcuts

- [ ] 15.1 Home shows recent notes, starred notes, open tasks and a scratch pad that keeps its text.
- [ ] 15.2 `?` shows the keyboard shortcuts list; Esc closes dialogs.
- [ ] 15.3 Ctrl+, opens Settings.
- [ ] 15.4 Tray icon menu: New note and New task bring the window forward; Quit Jotly closes the app.

## 16. New in 0.15

Quick delete
- [ ] 16.1 Hover a note in the list: a trash icon appears on the right; clicking it moves the note to trash.
- [ ] 16.2 Right-click a note: Add to Shortcuts, Duplicate, Move to trash.
- [ ] 16.3 Click a note in the list and press Delete: it goes to the trash.
- [ ] 16.4 After deleting, the "Moved to trash" message has an Undo button (about 6 seconds) that brings the note back.

Templates
- [ ] 16.5 The small button next to New note opens the template picker (also Ctrl+Shift+N and "New note from template" in Ctrl+K).
- [ ] 16.6 Pick a built-in template (Meeting notes, Daily journal, ...) → Use template creates a note with that content.
- [ ] 16.7 In a note, ••• → Save as template; it appears under "Your templates" with its formatting kept.
- [ ] 16.8 Delete one of your templates from the picker. Built-in templates can't be deleted.
- [ ] 16.9 Encrypted notes can't be saved as templates (a clear message appears).

Find in note (Ctrl+F)
- [ ] 16.10 With a note open, Ctrl+F opens a find bar above the note; matches are highlighted and the count shows "2 of 5".
- [ ] 16.11 Enter goes to the next match, Shift+Enter to the previous one; the note scrolls to it.
- [ ] 16.12 The Aa box makes the search case-sensitive.
- [ ] 16.13 Replace changes the current match; Replace all changes every match (Ctrl+Z undoes it).
- [ ] 16.14 Esc or × closes the bar and removes the highlights.

Select several notes
- [ ] 16.15 Ctrl-click (⌘-click on Mac) notes to pick several; Shift-click picks a range; Shift+Up/Down extends it.
- [ ] 16.16 Ctrl+A in the note list picks every note in the list.
- [ ] 16.17 A bar shows "N selected" with Move (to a notebook), Tag (pick a tag or New tag…), Star (Shortcuts), Trash and × (clear the selection).
- [ ] 16.18 Move to trash removes them all; Undo brings them all back.
- [ ] 16.19 Delete key, the hover trash icon and right-click (Add tag to N notes…, Move N notes to notebook…, Toggle Shortcuts, Move N notes to trash) all act on the whole selection.
- [ ] 16.20 A plain click, Esc, or switching notebook/tag clears the selection.
- [ ] 16.21 Each tag on a note has a round × on its top-right corner; clicking it removes that tag from the note (and its #hashtag text, if it came from one).
- [ ] 16.22 Adding a tag (Add tag on a note, or Tag in the multi-select bar) also writes it as a #hashtag on the note's first line, after any hashtags already there. Notes tagged from the list get it the next time you open them. Tags with spaces ("all note") can't be written as a hashtag and stay chip-only.

## Dropped

- Quick capture window: dropped (use Snagit or a new note instead). The tray menu no longer shows it.
- Web clipper browser extension: dropped. The old code is still in apps/clipper but isn't part of the app.
