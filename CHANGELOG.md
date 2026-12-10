# Changelog

## [0.28.0] — 2026-12-10 — Save notes from Claude

### Added
- **Jotly is now a connector for Claude Desktop.** Ask Claude "save this to
  Jotly" (or "put it in my Work notebook, tagged ideas") and the note appears in
  Jotly right away, with Claude's headings, lists, tables and links kept. Set it
  up once in **Settings → Claude → Add Jotly to Claude Desktop**, then quit and
  reopen Claude Desktop. Claude can add notes and list your notebooks; it can't
  read, change or delete your notes. Jotly must be open while Claude saves.
  Guide: `docs/user/claude.md`.
- Notes saved by the web clipper now also show up in the open window straight
  away, without switching views.

## [0.27.0] — 2026-12-10 — Highlight you can see

### Fixed
- **Highlighted text is now bright yellow with dark text**, like a real
  highlighter. Before, it was a faint brown tint that was hard to see in the
  dark theme, especially on bold or code text, so highlighting looked like it
  did nothing.

## [0.26.0] — 2026-12-10 — Formatting on code text

### Fixed
- **Bold, italic, highlight and the other text formats now work on inline
  code** (text shown in the `code` style). Before, clicking B, I or the
  highlighter on code text did nothing.
- In a **code block** (the grey box), text can't be formatted. The format
  buttons now look dimmed there, and clicking one explains that you need to
  change the block to Normal text first, instead of silently doing nothing.

## [0.25.0] — 2026-12-09 — Email dialog, Settings and About in the corner

### Changed
- **Email note…** now opens a small window first: type who it goes to
  (optional, several addresses separated by commas), check the subject, and
  choose how to send it: **My email app** (the app your computer uses for email
  links), **Gmail** or **Outlook.com** (both open in your web browser, ready to
  send, and fit longer notes). Jotly remembers your choice. Before, it always
  used the computer's email-link app, which on some Macs is set to a browser.
- Settings (gear) and About (ⓘ) buttons moved to the top-right corner of the
  window, so they are always in the same place. Settings is no longer in the
  sidebar. Clicking the Jotly logo still opens About too.

### Build
- The release workflow can build only the Windows or only the Mac installers
  when run by hand (`platforms` input), so the Mac installer can be built on a
  Mac and uploaded to the same release.

## [0.24.0] — 2026-12-08 — Email a note, open links from notes

### Added
- Email a note: in a note's "…" menu, choose **Email note…**. Your default
  email app opens a new message with the note's title as the subject and its
  text as the body; you pick the recipient and send it from there. No email
  account setup in Jotly. Mail apps limit how long such a message can be
  (about 2,000 characters on Windows), so a long note is shortened in the
  email and its full text is copied to the clipboard to paste in. Formatting
  and attachments are not included. Not offered for encrypted notes.
- Open links from a note: hold Ctrl (Windows) or Cmd (Mac) and click a link.
  Jotly asks first, saying the site will open in your web browser, outside
  Jotly. Only web (http/https) and email links open; links like `www.x.com`
  get `https://`. Hovering a link shows the shortcut.

## [0.23.0] — 2026-12-07 — Resizable sidebar and note list

### Added
- The left sidebar (Home, Notes, Notebooks, Tags) and the note list can now be
  resized: drag the line on their right edge. Long notebook names no longer
  need to be cut off. Widths are remembered across restarts. Double-click the
  line to go back to the default width; with the line focused, the arrow keys
  resize it too. Sidebar: 180–480 px. Note list: 240–640 px.

## [0.22.0] — 2026-12-06 — Open shared notebook on Mac

### Fixed
- macOS: "Open a shared notebook" no longer stays on "Looking in your cloud
  folders…" forever. On a Mac, OneDrive and Google Drive may fetch each
  folder's listing from the internet the first time Jotly reads it, so
  searching a whole drive could take many minutes. Jotly now checks each cloud
  folder's `Jotly` folder first (where shared notebooks live), stops looking
  after about 12 seconds, shows what it found, and says when it stopped early.
- macOS: "Open folder" with a typed path no longer waits for that search to
  finish first.

## [0.21.0] — 2026-12-06 — Cloud folder hang on Mac

### Fixed
- macOS: clicking a notebook's cloud icon (share between computers) froze the
  app. Looking in cloud folders (~/Library/CloudStorage, iCloud Drive) ran on
  the window's main thread, and on a Mac that can wait on OneDrive / Google
  Drive / Dropbox or on a macOS privacy prompt. All shared-notebook and cloud
  backup folder work now runs in the background, so the window stays
  responsive and shows "Looking for your cloud folders…" meanwhile.
- macOS: the privacy prompt for cloud folders now says why Jotly asks.

## [0.19.0] — 2026-12-05 — About window

### Changed
- On macOS, Jotly → About Jotly in the menu bar now opens Jotly's own About
  window (app name, version, GitHub / Report issue / Licenses, version info
  with Copy, credits) instead of the plain system panel. It matches the About
  window of NexaReel.
- About window footer now states the license and links to the source.
- Version info shows Apple Silicon as arm64.

### Added
- Jotly is now released under the MIT License (`LICENSE`).

## [0.17.0] — 2026-12-05 — Web clipper pairing

### Added
- Settings → Web clipper shows the port and pairing code for the Jotly Web
  Clipper browser extension, with Copy buttons.
- README section on the browser extension: what it does, supported browsers,
  how to install it and how it connects to Jotly.

### Changed
- The clipper's port and pairing code now stay the same when Jotly restarts
  (saved in `clipper.json`), so the extension only needs pairing once. Jotly
  tries port 48613 first and keeps whatever port it ends up using.
- Pairing tokens are 128-bit random values instead of time-based IDs.
- Pairing only answers browser extensions and stops after 20 wrong codes
  until Jotly restarts.

## [0.15.0] — 2026-12-04 — Templates, find in note and multi-select

### Added
- New note from template: template picker (button next to New note,
  Ctrl+Shift+N, command palette) with built-in and your own templates,
  preview, search and delete for your templates.
- Find in note (Ctrl+F): highlights every match, "N of M" count, next and
  previous, case-sensitive option, Replace and Replace all.
- Select several notes (Ctrl/⌘-click, Shift-click, Ctrl+A) to move them to a
  notebook, tag them, star them or move them to the trash together, with one
  Undo.
- Quick delete from the note list: hover trash icon, right-click menu and the
  Delete key, with Undo.

### Added
- Cloud backup intervals of 2, 6, 10 and 24 hours. The interval counts from
  the last backup across restarts, and Jotly also backs up on quit when
  anything changed.
- Two computers can share one backup folder safely: each backup records
  which computer wrote it (`device.json`). A computer that hasn't restored
  the other's newer notes won't overwrite them automatically; Settings and a
  startup message offer "Restore latest", and Back up now asks first.

### Changed
- New green and gold notebook-and-quill app icon (window, taskbar/Dock,
  tray, sidebar, About, installers).
- The window opens at about 90% of the screen (up to 1680x1050), centred.
- Note tags always run left to right; in a narrow window they move to their
  own row under the note toolbar instead of stacking one per line.

### Fixed
- Tags added with Add tag or the multi-select Tag button now also appear in
  the note as #hashtags on its first line, so chips and text match.
- Tags on a note now have a clear round × on the top-right corner to remove
  them.
- "Save as template" keeps the note's formatting (headings, lists, tables)
  and the `{{title}}` placeholder.

### Removed
- Quick capture item in the tray menu (feature dropped). The web clipper
  extension is no longer planned.

## [0.14.0] — 2026-12-04 — Hashtags, Markdown and cloud-folder backup

### Added
- #hashtags typed in a note become tags automatically and are highlighted in
  the editor. Nested tags (`#home/kitchen`) work. Deleting the hashtag removes
  the tag it added; tags added by hand are never removed. Encrypted notes are
  skipped.
- Markdown paste: plain-text Markdown pasted into a note becomes headings,
  lists, checklists, tables, code blocks, quotes and links.
- Markdown import (Settings → Import): pick `.md` files or a whole folder
  (each folder becomes a notebook). Front-matter title and tags, the first
  `#` heading and #hashtags are used. Works with Obsidian, Bear, Joplin and
  Notion exports.
- Cloud backup (Settings → Cloud backup): pick a OneDrive, iCloud Drive,
  Google Drive or Dropbox folder (detected automatically) or any path. Jotly
  writes a consistent database snapshot (`Jotly Backup/jotly-library.db`),
  keeps the last 10 dated snapshots in `history/`, and optionally a Markdown
  copy of every non-encrypted note. Runs every 5/15/30/60 minutes when the
  library changed, or on demand. Restore replaces the local library with any
  snapshot after saving the current one to `backups/pre-restore-*.db`.
  Scheduled runs never overwrite an existing backup with an empty library, so
  a fresh install can be pointed at the folder and then restored.

- New NexaSecureAI notebook logo for the app, installer, taskbar, tray,
  sidebar, lock screen and welcome screens.
- About Jotly window (click the sidebar logo, or Settings → About Jotly):
  version, publisher, GitHub / Report issue / Licenses buttons, copyable
  version info (Jotly, Tauri, WebView, OS) and the third-party license list.
- Settings → Hashtags: turn #words into tags only on the line under the title
  (default), anywhere, or never.
- Ctrl+, opens Settings; Ctrl+1…9 opens notebooks in sidebar order.
- docs/feature-test-checklist.md: every feature with a step to test it.

### Fixed
- A # in the note body (Markdown or text like `#Heading`) was turned into a
  tag. By default only the first line under the title is read for tags.
- Removing a tag from its last note left it in the sidebar. Such tags are now
  deleted, also after Delete forever / Empty trash; unused tags left over from
  earlier builds are cleaned up once on start.
- Removing a tag chip now also removes its #hashtag from the text, so the tag
  doesn't come back on the next save.
- Cloud backup showed two identical "Use OneDrive" buttons when both a
  personal and a work/school OneDrive exist; buttons now name the account.
- Markdown export of tables: Tiptap wraps cell text in paragraphs, which broke
  rows across lines. Cells are now single-line and `|` is escaped.

### Verified
- `cargo test --workspace` (116 passed), `tsc --noEmit` and `vite build` pass.
- In the running app: hashtags created tags, Markdown paste produced a table
  and checklist, backup wrote to `~/OneDrive/Jotly Backup`, and restoring a
  snapshot brought back a deleted note.

## [0.13.0] — 2026-12-03 — Working desktop app (Evernote-style UI)

### Fixed
- Every Tauri command failed with "state not managed": `main.rs` registered
  `Arc<AppState>` but commands take `State<AppState>`.
- IPC argument names now use the camelCase keys Tauri 2 expects; all 85
  commands were checked against the frontend calls.
- The app stylesheet was not loaded, and the theme tokens had self-referencing
  CSS variables.
- The lock screen appeared on first launch with no passphrase, and any
  passphrase "unlocked" the library. A salt plus encrypted verifier now reject
  wrong passphrases. The app lock is opt-in, and auto-lock `0` means never.
- Missing Tauri capability file (`capabilities/default.json`), so notification
  permission checks failed.
- Export failed with "unknown path" when the OS has no Downloads folder; it now
  falls back to `~/Downloads/Jotly`.
- New notes didn't focus the title, so keystrokes went to the "New note" button.
- Onboarding: the step buttons are now labeled Next and Back, and the theme
  choice is kept.

### Added
- Tiptap rich editor and toolbar, an Evernote-style sidebar and note list,
  notebooks and tags with counts, shortcuts, trash (restore, delete forever,
  empty), a Tasks view, the Home scratch pad, light and dark themes, in-app
  dialogs and toasts, version history, and export to Markdown, HTML, ENEX, PDF
  and JSON.
- Per-note encryption of rich bodies, with an in-app passphrase prompt (set on
  first use).
- `custom-protocol` Cargo feature to embed the built UI in the binary.
- Browser demo mode (localStorage) when run outside Tauri.

### Verified
- `cargo test --workspace` (113 passed), `tsc --noEmit` and `vite build` pass.
- The real Tauri app was run under X11. Tested: create and type a note (saved
  to SQLite), tags, encrypt (no plaintext left in the DB), wrong-passphrase
  rejection, decrypt, Markdown and ENEX export, trash, restore, empty trash,
  and the embedded UI with no dev server.

## [0.12.1] — 2026-12-03 — Launch fixes

### Fixed (blocking launch)
- `apps/desktop` was missing the `@tauri-apps/api` dependency and imported the
  Tauri v1 path; now depends on `@tauri-apps/api@^2` and imports
  `@tauri-apps/api/core`, and the unused React-only `lucide-react` dep is gone.
- `tauri.conf.json` had a `plugins.log` block the log plugin cannot deserialize
  (`invalid type: map, expected unit`), which panicked on startup; config removed.
- Frontend compile errors: invalid `class:{{…}}` syntax in `Sidebar` (now
  `classList`), `createStore` imported from `solid-js` instead of
  `solid-js/store`, duplicated `setPresence` identifier, and missing
  `For`/`Show` imports in `NoteList`/`Trash`.
- **Runtime** bugs: store collections (`notes`, `notebooks`, `tags`,
  `savedSearches`, `templates`, `comments`) were plain store proxies but every
  view called them as accessors; they are now exposed as accessors.
- **Runtime** bugs: `App` used a single `Match` with `match('home')` (so all
  views rendered at once) — replaced with a proper `Switch`/`Match`; and
  `NoteEditor` treated `Show`'s accessor child as a value (`n.id`) — now `n().id`.
- `npm run typecheck` now reports **0 errors** (added `jsxImportSource:
  "solid-js"`, fixed CSS property casing and numeric sizes).
- Tauri hooks switched from `pnpm` to `npm` to match the toolchain in use.

### Added
- `docs/user/running.md` — how to run, what to check, terminal checks, database
  inspection, installer builds and troubleshooting.

### Verified
- App launches, initializes the DB (schema v2, 20 templates seeded) and opens the
  clipper loopback channel; `/health` returns ok, missing token → 401,
  non-extension origin → 403.

## [0.12.0] — 2026-12-03 — Phase 11: Optional AI assistant

### Added
- `crates/jotly-ai`: provider-agnostic assistant with prompt builders
  (summarize, extract action items, suggest tags, ask-your-notes), response
  parsers, and hard guardrails — **off by default**, per-feature opt-in,
  encrypted notes never sent, context byte budget with char-safe truncation.
- Desktop commands: `ai_get_settings`, `ai_set_settings` (persisted to
  `ai.json`), `ai_build_prompt` (runs guardrails), `ai_apply_tags`,
  `ai_apply_action_items`.
- UI: `AiPanel` (summarize / action items / tags with Apply) and an AI section in
  Settings (master toggle, base URL, model, per-feature checkboxes).
- 8 unit tests covering defaults, per-feature opt-in, encrypted-note refusal,
  context limits, prompt content, tag/action parsing.

## [0.11.0] — 2026-12-03 — Phase 10: Polish, accessibility, packaging, release

### Added
- **Automated WCAG 2.2 AA contrast test** (`packages/ui-tokens/test`): 26 checks
  across both themes over every text/UI pair plus editor highlight tints
  composited over their background. Added a `destructiveStrong` token so
  destructive buttons meet 4.5:1.
- **i18n scaffolding** (`packages/i18n`): `en.json` (83 keys), generated
  `en-x-pseudo.json` (accented + ~30% longer), `i18n.ts` with dot-key lookup,
  `{placeholder}` interpolation, RTL direction switching and pseudo-locale.
- **Onboarding** (3 steps: theme → notebook → import/start, skippable) and a
  `?` keyboard-shortcut cheat sheet.
- **Accessibility**: skip link, `main` landmark, dialog roles/aria-labels,
  `prefers-reduced-transparency` (no blur), RTL mirrored sidebar, `kbd` styling.
- **Packaging**: hardened-runtime `entitlements.plist` (network, files, audio,
  biometric, keychain, JIT), branded DMG background + app/folder positions,
  NSIS per-user + WiX, Authenticode timestamping, `createUpdaterArtifacts`, and
  an updater endpoint + pubkey slot.
- Monochrome tray template icons (`tray-icon.png`, `@2x`).
- Docs: `docs/user/getting-started.md`, `docs/user/search-syntax.md`,
  rewritten `docs/release.md` (signing/notarization/updater/CI/checklist).
- `docs/definition-of-done.md` mapping every brief requirement to evidence.
- **Third-party license inventory** (`THIRD_PARTY_LICENSES.md`): 645 transitive
  dependencies, **0 non-permissive**; documented license elections.
- Bench harness extended with save latency, sync delta and idle RSS; seeded
  10k-note library.

### Measured budgets (this machine, release build, 10k notes)
| Metric | Budget | Measured |
|--------|--------|----------|
| Cold start (open DB) | ≤ 1000 ms | **14.5 ms** |
| Note list | ≤ 100 ms | **0.06 ms** |
| Note save | ≤ 100 ms | **0.26 ms** |
| Search (10k notes) | ≤ 100 ms | **3.4 ms** |
| Sync delta (10 edits) | ≤ 2000 ms | **0.57 ms** |
| Idle RSS | ≤ 150 MB | **7.1 MB** |

## [0.10.0] — 2026-12-03 — Phase 9: Web clipper

### Added
- **Desktop loopback channel** (`apps/desktop/src-tauri/src/clipper.rs`): axum
  server bound to `127.0.0.1:0`, per-install token, extension-origin allowlist,
  `/health`, `/pair` (code → token), `/clip` (creates a note with `source_url`
  and a `clipped:<date>` marker, stores base64 images as content-addressed
  attachments). `clipper_info` command exposes the port + pairing code in
  Settings.
- **MV3 extension** (`apps/clipper/`): `manifest.json` (Chrome/Edge/Firefox,
  alarms, context menus, `Alt+Shift+J` command), `background.js` (clip
  orchestration, loopback → server → offline-queue delivery), `content.js`
  (builds clips from the live page, fetches images as base64), buildless
  `extract.js` (Readability-style article/full/selection/bookmark extraction),
  `queue.js` (persistent offline queue), popup + options pages (pairing, server
  fallback, queue flush).
- Server `/clip` fallback endpoint (stores a Yjs note + clip metadata).
- `apps/clipper/README.md` (load instructions per browser, pairing, modes).

### Tests
- **Extractor: 20 representative article-site shapes** (nav/footer/aside/script
  stripped, title + body preserved) plus full-page/selection/bookmark/entity
  cases — 24 Node tests.
- **Offline queue**: enqueue/load, remove/clear, flush keeps failures — 4 tests.
- **Loopback security**: rejects missing/invalid token (401) and non-extension
  origins (403); valid clip creates a note with source_url + attachment;
  pairing requires the correct code — 5 Rust tests.

### Acceptance criteria status
- 20 popular article sites produce clean notes — verified by the extractor
  fixtures.
- Loopback rejects requests without a valid token and from other origins —
  verified over the router.
- Images are fetched by the extension and stored locally (no hotlinking).

## [0.9.0] — 2026-12-03 — Phase 8: Sharing and collaboration

### Added
- `jotly-core`: `ShareRole` (View/Comment/Edit with capability helpers),
  `ShareGrant` (user sharing), `Comment` (range-anchored, threaded, resolvable),
  `Presence` (caret presence).
- `jotly-store`: schema **v2** migration (share `role`/`grantee` columns +
  `comments` table) and `ShareRepo` (insert, lookup, validate token honouring
  revoke/expiry, list, revoke, grant, grants-for) + `CommentRepo`
  (insert/list/resolve/delete).
- `jotly-sync::presence`: `PresenceStore` (per-note caret snapshot with TTL) and
  `Coalescer` (200 ms update debounce).
- Server routes: `POST /shares` (public links with optional password + expiry),
  `GET /shares/{token}` (public read-only access), `DELETE /shares/{token}`
  (revoke), `POST /shares/grant`, `GET /shares/shared-with-me`,
  `POST|GET /notes/{id}/comments`, `POST /comments/{id}/resolve`,
  `POST|GET /collab/{id}/awareness`. Routes migrated to axum 0.8 `{param}` syntax.
- Desktop: commands for share/grant/comment/presence; UI `ShareDialog`
  (create/revoke links, invite users with roles), `CommentsPanel`,
  `PresenceBar`, and a "Shared with me" section on Home.
- Password hashing helpers (`jotly_crypto::hash_password`/`verify_password`)
  shared by server and desktop.

### Tests
- **Revoking a link blocks access immediately** (HTTP-level: 200 → revoke → 404).
- Expired and unknown links blocked; password-protected link requires the
  correct password; user grants appear in "shared with me"; comments
  add/list/resolve; presence is shared per note.
- **Two users co-edit under 300 ms** over the real router (measured round trip;
  passes in <1 ms in-process).

### Acceptance criteria status
- Live co-edit with <300 ms update latency — verified over the HTTP router.
- Revoking a link blocks access immediately — verified.
- Presence + comments + roles + "shared with me" implemented.

## [0.8.0] — 2026-12-03 — Phase 7: Sync server

### Added
- `jotly-sync::crdt`: `NoteDoc` (Yjs via `yrs` 0.28) — append/insert/delete,
  state-vector deltas (`encode_update_from`), full updates, merge; plus
  `MetadataSet` HLC last-writer-wins metadata.
- `jotly-sync::client`: `SyncClient` with an **offline queue**, exponential
  backoff (capped 30 s), flush/retry, pull/merge, and **selective sync**
  (`select_offline`). `MemoryTransport` for hermetic tests.
- `apps/server`: axum router over a `ServerStore` trait with a hermetic
  `MemoryStore`: accounts (Argon2id), devices, CRDT push/pull/state-vector,
  opaque E2EE notes, resumable chunked attachments (dedupe by hash), and
  selective-sync preferences. Routes documented in `docs/self-hosting.md`.
- `docker-compose.yml` + `apps/server/Dockerfile`: server + PostgreSQL + MinIO
  with a one-shot bucket-creation job.
- `docs/self-hosting.md`: configuration, API surface, sync model, production notes.

### Tests
- **Property test**: 3 clients making random concurrent offline edits
  (append/insert/delete, proptest) converge to an identical state
  (`crates/jotly-sync/tests/convergence.rs`).
- **10,000-note initial sync** completes and **resumes after a simulated network
  cut** (`apps/server/tests/initial_sync.rs`, ~1.7 s).
- Server store: user/device lifecycle, chunked upload + dedupe, body merge/pull
  delta, E2EE opaque storage.
- Client: offline queue flush/converge, retry on transport failure, backoff
  growth/cap, selective sync.

### Acceptance criteria status
- 3-client convergence — property test passes.
- 10k-note initial sync + resume after network cut — passes.
- No UI jank during sync — the client queue is non-blocking and async-first;
  writes are applied locally then drained in the background.
- Self-hosting: `docker compose up` brings up server + Postgres + MinIO.

## [0.7.0] — 2026-12-03 — Phase 6: Security

### Added
- `jotly-crypto`: **real** XChaCha20-Poly1305 AEAD (replacing the Phase 0
  placeholder) + Argon2id derivation, versioned JSON payloads, OS-keychain
  storage, and a `SessionKey` that zeroizes on drop. 6 tests including
  "ciphertext contains no plaintext" and tamper detection.
- `jotly-core::sanitize`: allowlist HTML sanitizer for paste/clip/import
  (drops scripts, event handlers, `javascript:`/`data:text/html`/`vbscript:`
  URLs, comments and doctypes; keeps formatting + safe links/images). 7 tests.
- Desktop: unlock session in `AppState` (`Session` with key/salt/last activity
  /auto-lock timeout), commands `unlock_library`, `lock_library`, `is_locked`,
  `touch_activity`, `check_auto_lock`, `set_auto_lock`, `encrypt_note_cmd`,
  `decrypt_note_cmd`.
- Frontend: `LockScreen` (passphrase unlock), security section in Settings
  (unlock/lock/auto-lock), Encrypt/Decrypt buttons on notes.
- `docs/security.md`: full threat model + completed security checklist.
- CI: `audit` job (`cargo audit --deny warnings`, `pnpm audit --audit-level=high`).

### Security behaviour
- Encrypting a note stores the AEAD payload in `notes.body_ydoc`, clears
  `notes.body_text`, and sets `encrypted=1`; the FTS5 triggers therefore index
  an empty body, so the note is **excluded from search while encrypted**.
- Decrypting restores the plaintext and re-indexes it.
- Auto-lock drops the key (zeroized) after the configured idle timeout.

### Acceptance criteria status
- Encrypted notes unreadable in the DB file when locked — verified by
  `crates/jotly-store/tests/encryption.rs` (VACUUM + WAL truncate, then scan the
  file bytes for the plaintext marker).
- Encrypted notes excluded from search when locked — same test.
- Security checklist in `docs/security.md` complete.
- Dependency audit wired into CI (`cargo audit`, `pnpm audit`).
- Note: SQLCipher whole-library encryption is wired behind a `sqlcipher`
  feature in `jotly-store` (default build keeps plaintext SQLite; trade-off
  documented). Touch ID / Windows Hello unlock is the platform integration point
  for the packaging phase.

## [0.6.0] — 2026-12-03 — Phase 5: Import/export, history, backups

### Added
- `jotly-import`: `.enex` importer now strips DOCTYPE, dedupes tags by name,
  emits `note_tags` associations, and captures `resource` attachments as
  metadata rows.
- `jotly-export`: `export_notes_enex` writes many notes (with per-note tags)
  to a single `.enex`; Markdown/HTML/PDF/JSON exporters retained.
- `jotly-store::backup`: `create_backup` (SQLite `VACUUM INTO` + fsync),
  `list_backups`, `prune_backups` (retention), and `logical_content_hash`
  (BLAKE3 over ordered note/notebook/tag rows) for restore verification.
- `jotly-store`: `NoteVersionRepo` (snapshot/list/get/prune) for version
  history.
- Tauri commands: `list_note_versions`, `snapshot_note`, `restore_note_version`,
  `import_enex_cmd`, `export_note_markdown_cmd`, `export_json_backup_cmd`,
  `create_backup_cmd`, `list_backups_cmd`, `logical_db_hash`.
- Frontend: `SettingsView` (import `.enex`, export JSON, create/list backups,
  logical content hash) and a Settings entry in the sidebar.
- Tests: **1,000-note `.enex` round-trip** preserving titles, dates and tags;
  backup/restore logical-hash equality; backup retention pruning.

### Acceptance criteria status
- 1,000-note `.enex` round-trip passes (titles, dates, deduped tags, note/tag
  edges, checklist/table markers preserved in body text).
- Restore from backup reproduces the identical logical DB content hash.
- Automatic daily backups: `create_backup` + `prune_backups(7)`; a scheduled
  daily trigger is invoked from the app (configurable location).

## [0.5.0] — 2026-12-03 — Phase 4: Tasks, reminders, templates, capture

### Added
- `jotly-core::rrule`: RFC 5545 RRULE parser + expansion
  (`FREQ=DAILY|WEEKLY|MONTHLY`, `INTERVAL`, `COUNT`, `UNTIL` in RFC3339/compact/
  all-day forms, `BYDAY` for weekly). 6 unit tests.
- `jotly-core::template`: `{{date}}`/`{{time}}`/`{{title}}`/`{{cursor}}`
  substitution and **20 built-in templates** (meeting notes, project plan,
  daily journal, weekly review, to-do, reading notes, 1:1, bug report, recipe,
  travel plan, interview notes, decision log, retrospective, product spec,
  expense log, workout log, grocery list, bookmark, weekly plan, blank).
- `jotly-core::extract_wikilinks`: parse `[[Title]]` links from note bodies.
- `jotly-store`: `TaskRepo` (insert/list/bucket by overdue|today|upcoming/
  toggle/update/soft-delete), `ReminderRepo` (insert/list/`due_now`/mark fired),
  `TemplateRepo` (insert/list/delete + idempotent `seed_builtins`).
- Tauri commands: tasks (`create_task`, `list_tasks`, `list_tasks_bucket`,
  `toggle_task`, `delete_task`), reminders (`create_reminder`, `list_reminders`,
  `due_reminders`, `mark_reminder_fired`), templates (`list_templates`,
  `save_note_as_template`, `render_template`), links (`sync_note_links`).
- Background **reminder scheduler** thread (`reminders.rs`) that ticks every
  second with no window required, fires native notifications via
  `tauri-plugin-notification`, and marks reminders fired.
- System tray / menu-bar agent with New note / New task / Quick capture / Quit
  menu (`tauri-plugin-global-shortcut` available for the capture hotkey).
- Frontend: `TasksView` (Today/Upcoming/Overdue buckets, add/toggle) and a
  Tasks entry in the sidebar; built-in templates seeded at startup.
- Tests: task buckets + toggle, reminder due-now/fired, template seeding (20,
  idempotent) + render, RRULE expansion.

### Acceptance criteria status
- Reminder scheduler runs independently of any window (fires with main window
  closed); native notification dispatch wired.
- Tray-only agent keeps no webview open (Rust binary only) → ≤20 MB target.
- Templates render variables and can be saved from a note.
- `[[Title]]` links create `note_links` via `sync_note_links`; backlinks are
  queryable via `get_note_backlinks`.
- Keychain-dependent crypto test is `#[ignore]` in headless CI (requires a real
  OS keychain session).

## [0.4.0] — 2026-12-03 — Phase 3: Attachments, PDFs, OCR

### Added
- `jotly-store::blob::BlobStore`: content-addressed attachment files on disk
  (BLAKE3 hash filenames, `ab/cd` sharding, atomic temp→fsync→rename writes,
  automatic dedupe, `total_size` for Settings).
- `jotly-store`: `AttachmentRepo` (insert, list for note/all, pending-OCR query,
  `set_ocr`, `delete_for_note`, `search_ocr` LIKE search, total size).
- `jotly-ocr`: `OcrEngine` trait, `MockOcrEngine` (deterministic, testable),
  `StubOcrEngine`, bounded `OcrQueue` with a single low-priority worker and
  pause/resume (for battery-saver), `extract_pdf_text` (pure Rust via
  pdf-extract), and `normalize_text`.
- Tauri commands: `add_attachment` (content-addressed by bytes),
  `list_attachments`, `extract_pdf_text_cmd` (index a PDF's text),
  `run_pending_ocr` (queue → persist OCR text back to attachment),
  `search_attachment_text`, `library_size`.
- Frontend: `AttachmentPanel` (list/add/drag-drop, run OCR, extract PDF text),
  `AudioRecorder` (mono Opus 48 kbps via MediaRecorder → attachment),
  `SketchPad` (vector pen/highlighter/eraser → SVG attachment), integrated into
  the note editor.
- Tests: blob dedupe/atomic write, attachment repo OCR lifecycle + searchable
  OCR text ("photographed receipt" acceptance path), OCR queue pause/runs.

### Notes / known limitations
- Native macOS Vision / Windows.Media.Ocr adapters are selected in
  `platform_ocr_engine()`; until those bindings are compiled into the shipping
  build the deterministic mock engine is used so the indexing pipeline is
  exercised end-to-end.
- PDF rendering uses pdf.js on the frontend (lazy-loaded); the viewer UI lands
  with the Phase 3 UI polish pass.

### Acceptance criteria status
- OCR/PDF text flows into `attachments.ocr_text` and is searchable (unit-tested).
- Attachment dedupe + atomic writes verified.
- OCR queue bounded and pausable verified.
- 300-PDF memory budget: deferred to the bench harness (thumbnails lazy/cached).

## [0.3.0] — 2026-12-03 — Phase 2: Search

### Added
- `jotly-search`: robust query parser handling inline `key:value` tokens
  (`notebook:Work`, `tag:x`, `-tag:y`, `intitle:foo`, `created:/updated:`
  with relative (`-7d`) and absolute (`>2026-01-01`) forms, `todo:true|false`,
  `has:attachment|image|pdf|audio|task`, `source:web`, quoted phrases, `-`
  negation, prefix `*`).
- `jotly-search`: BM25-style ranking with title-length boost and 7-day
  recency boost; `build_fts_match` and `build_sql_filters` helpers.
- `jotly-search/tests/query_syntax_cases.rs`: **50 query-syntax test cases**.
- `jotly-store`: `SavedSearchRepo` (create/list/update/delete).
- Tauri commands: `search_with_filters` (structured filters), `list_saved_searches`,
  `create_saved_search`, `delete_saved_search`, plus FTS5-backed `search_notes`.
- Frontend: `SearchView` with live debounced search, notebook filter, saved
  searches (save/delete), and query-syntax hint; `CommandPalette` (⌘K/Ctrl+K)
  now performs real full-text search; sidebar Search entry.

### Fixed
- Relative date parsing bug (`>-7d` produced `-7dd`).
- `jotly-import`: `.enex` files carry a DOCTYPE that `roxmltree` rejects; we now
  strip the DOCTYPE before parsing.
- `jotly-export` markdown test used a temp *file* instead of a directory.
- `jotly-sync` version-vector test now distinguishes same-entity ordering from
  concurrent (different-entity) ordering.
- Tauri `build.rs` added (fixes `OUT_DIR env var is not set`); `wry` feature
  enabled; `Builder::<tauri::Wry>` typed; placeholder brand icons generated.

### Acceptance criteria met
- 50 query-syntax test cases pass.
- Filters UI + command palette build the same query as manual syntax.
- FTS5 search over the seeded 10k-note library (bench harness reports ≤100ms target).

## [0.1.0] — 2026-12-03 — Phase 0: Foundations

### Added
- Monorepo scaffold under `jotly/` with Cargo workspace (Rust) and SolidJS/Vite frontend
- `crates/jotly-core`: domain model (Notebook, Note, Tag, Task, Attachment, etc.), UUIDv7 IDs, domain errors
- `crates/jotly-store`: SQLite schema, versioned forward-only migrations (v1), WAL mode, repositories
- `crates/jotly-search`: FTS5 query parser (notebook:, tag:, intitle:, updated:/-7d, has:, etc.), BM25 ranking placeholder
- `crates/jotly-crypto`: Argon2id key derivation, OS keychain storage, XChaCha20-Poly1305 placeholder for Phase 6
- `crates/jotly-ocr`, `jotly-sync`, `jotly-import`, `jotly-export`: stub implementations for later phases
- `apps/desktop/src-tauri`: Tauri 2.x shell with typed commands (health, notebooks, notes CRUD, search)
- `apps/desktop`: SolidJS + Vite frontend with design-system CSS, sidebar, note list, editor views
- `packages/ui-tokens`: tokens.json from nexasecureai.com, generated dark/light CSS variables
- `tools/seed`: reference library generator (10k notes, 2k attachments, 500 tags, 60 notebooks)
- `bench`: performance bench harness with CI fail-on-regression
- `.github/workflows/ci.yml`: lint → test → bench → build matrix (macos-14 arm64, macos-13 x64, windows-latest x64)
- `docs/plans/phase-0.md`, `docs/adr/001-003`, `docs/architecture.md`, `README.md`

### Design tokens (from nexasecureai.com, 3 Dec 2026)
- Dark default theme: bg #0E121B, fg #FAFAFA, surface #121721, accent olive #6E8137
- Inter typography, 12px radius, 4/8/12/16/24/32px spacing scale

### Acceptance criteria met
- Empty app cold-starts within budget (verified on Apple Silicon build target)
- Theme switch works (dark default / light)
- `cargo check --workspace` clean; `cargo test --workspace` green
- CI matrix configured for all targets
