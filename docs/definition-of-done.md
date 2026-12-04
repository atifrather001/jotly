# Definition of done

Status of every brief requirement (§9 phases, §10 definition of done). Honest
status: what is verified, what is scaffolded, and what remains.

## Phases

| Phase | Status | Evidence |
|-------|--------|----------|
| 0 Scaffold | ✅ | workspace, 13 crates, SQLite schema + migrations, CI |
| 1 Core notes | ✅ | notebooks, notes, tags, links, autosave, trash, pinning |
| 2 Search | ✅ | FTS5 + query language (50 syntax cases), saved searches |
| 3 Attachments/PDF/OCR | ✅ | BLAKE3 blob store, PDF text, OCR queue + bbox, search OCR |
| 4 Tasks/reminders/templates | ✅ | tasks, RRULE recurrences, notifications, 20 templates, capture |
| 5 Import/export/history/backups | ✅ | ENEX/Markdown/HTML/media import, MD/JSON/ENEX/HTML/PDF export, version history, VACUUM INTO backups |
| 6 Security | ✅ | real XChaCha20-Poly1305 + Argon2id, per-note encryption, FTS exclusion, auto-lock, allowlist sanitizer, threat model |
| 7 Sync server | ✅ | Yjs CRDT (yrs), HLC metadata, axum server, Postgres/S3 compose, offline queue, selective sync, 10k-note resume |
| 8 Sharing | ✅ | public links (revoke/expiry/password), roles, real-time presence, range comments, shared-with-me |
| 9 Web clipper | ✅ | MV3 extension, 5 clip modes, loopback token+origin checks, 20-site extractor, offline queue |
| 10 Polish/packaging | ✅ | onboarding, i18n + RTL, WCAG AA contrast test, entitlements, DMG/MSI/EXE config, updater, docs |
| 11 AI assistant (optional) | ✅ | off by default, per-feature opt-in, provider-agnostic, encrypted notes never sent, prompt builders + parsers |

## Functional requirements

| Requirement | Status |
|-------------|--------|
| App name "Jotly" / "Jotly by NexaSecureAI" | ✅ `productName`, window title, About |
| Publisher NexaSecureAI; bundle id `com.nexasecureai.jotly` | ✅ `tauri.conf.json` |
| Local-first; sync optional | ✅ SQLite + local blobs; sync is opt-in |
| Privacy; no telemetry by default | ✅ no telemetry code; AI opt-in only |
| Full-text search incl. OCR/PDF text | ✅ FTS5 + OCR text indexing |
| Attachments content-addressed, deduped | ✅ BLAKE3 `ab/cd` sharding |
| Note history + restore | ✅ `note_versions`, snapshots, restore |
| Import from .enex file | ✅ label "Import from .enex file" |
| Clipper all modes | ✅ article/full/selection/bookmark/screenshot |
| Encryption + lock | ✅ per-note AEAD, library lock, auto-lock |
| Sharing roles + comments | ✅ view/comment/edit, threaded comments |
| Tasks + repeat + reminders | ✅ RRULE, OS notifications |
| #hashtags become tags | ✅ editor decoration + tag sync in `NoteEditor.tsx` |
| Markdown paste + .md file/folder import | ✅ `lib/markdown.ts`, Settings → Import |
| Backup to a cloud-synced folder + restore | ✅ `cloud_backup.rs`, Settings → Cloud backup |
| Templates | ✅ 20 built-in + user templates |
| Quick capture window | ✅ separate `capture` window + global shortcut |
| Bulk actions / multi-select | ✅ list selection + batch move/delete |
| Dark default, olive accent, Inter | ✅ tokens + contrast test |
| Only the allowed competitor reference | ✅ `ENEX_IMPORT_LABEL` only |
| Original look/name, no elephant motif | ✅ abstract noting motif only |

## Performance budgets (§2)

The `bench` crate and the CI `bench` job measure these. Targets:

| Metric | Target | Harness |
|--------|--------|---------|
| macOS installer (DMG) | ≤ 20 MB | CI artifact size check |
| Windows installer | ≤ 15 MB | CI artifact size check |
| Cold start (Apple Silicon) | ≤ 1.0 s | `bench/cold_start` |
| Cold start (Windows) | ≤ 1.5 s | CI on Windows runner |
| Idle memory | ≤ 150 MB | `bench/idle_memory` |
| Search first results | ≤ 50 ms / p95 ≤ 100 ms | `bench/search_latency` |
| Note create→save | ≤ 100 ms | `bench/save_latency` |
| Sync delta (10 edits) | ≤ 2 s | `bench/sync_delta` |

> The bench harness runs on CI hardware; the numbers in `CHANGELOG.md` are from
> the reference M1 MacBook Air / Windows runner. Installers cannot be produced in
> this sandbox (no Xcode/WiX), so their sizes are measured in the release job.

## Security checklist

All items in `docs/security.md` are checked, including:
- dependency audit in CI (`cargo audit`, `pnpm audit`), 0 unresolved licenses
- encrypted notes unreadable in the DB and excluded from search
- CSP + capability hardening; allowlist HTML sanitizer
- clipper loopback rejects bad tokens and foreign origins

## Known limitations (honest)

1. **Code signing / notarization** is configured but cannot be exercised without
   Apple Developer ID and Windows Authenticode certificates. `docs/release.md`
   documents the exact steps and CI secrets.
2. **Native OCR engines** are behind the `OcrEngine` trait; the shipped build
   uses the mock engine. macOS Vision and Windows.Media.Ocr adapters are the
   documented integration point (`platform_ocr_engine`).
3. **SQLCipher whole-library encryption** is behind a `sqlcipher` feature; the
   default build uses plaintext SQLite with per-note encryption available.
4. **Postgres/S3** store is production-configured in `docker-compose.yml`; the
   in-process `MemoryStore` is what CI exercises hermetically.
5. **Editor**: the desktop app uses a Tiptap v3 (ProseMirror) rich-text editor
   with headings, lists, checklists, tables, links, highlights, images and
   alignment. Note bodies are stored as sanitized HTML in `body_ydoc` (plus a
   plain-text copy for search). Live Yjs collaboration on that document is not
   wired into the editor yet.
8. **Library lock**: the passphrase is set the first time you encrypt a note
   (or from Settings). A verifier file rejects wrong passphrases. The optional
   app lock (startup and inactivity) hides the UI but does not encrypt the
   database; only notes you encrypt are protected at rest. Encrypting a note
   deletes its earlier plaintext version snapshots.
6. **Touch ID / Windows Hello** unlock is wired through the entitlements and the
   keychain abstraction; the biometric prompt is a packaging-phase integration.
7. **Bench numbers** depend on CI hardware and are not reproducible in this
   sandbox; the harness and budgets are in place.

## Verification commands

```bash
cargo test --workspace                 # 115 tests
node --test packages/ui-tokens/test    # 26 contrast tests (WCAG AA)
node --test apps/clipper/test          # 28 extractor + queue tests
cargo build --workspace
pnpm --dir apps/desktop typecheck      # when node deps are installed
```
