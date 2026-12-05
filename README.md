# Jotly by NexaSecureAI

Offline-first, privacy-focused note-taking and personal knowledge app for macOS and Windows.

Built with **Tauri 2.x**, **Rust**, **SolidJS**, **SQLite**, and **ProseMirror**. No Electron, no Chromium.

## Product identity
- App name: **Jotly**
- Full name: **Jotly by NexaSecureAI**
- Publisher: **NexaSecureAI**
- Bundle id: `com.nexasecureai.jotly`

## Run it

```bash
cd apps/desktop && npm install      # one-time UI deps
npm run build                       # build the UI into dist/
cd ../.. && cargo build -p jotly-desktop --features custom-protocol
./target/debug/jotly-desktop        # opens the app
```

`--features custom-protocol` embeds the built UI. Without it the binary loads
the Vite dev server (`npm run dev` in `apps/desktop`). Running `npm run dev` alone
and opening `http://localhost:5173` in a browser gives a demo mode backed by
localStorage.

For hot-reload dev mode, tests, budget checks and troubleshooting see
[docs/user/running.md](docs/user/running.md).

## Status

All 11 phases are implemented. See [docs/definition-of-done.md](docs/definition-of-done.md)
for the requirement-by-requirement status and known limitations, and
[CHANGELOG.md](CHANGELOG.md) for the measured performance budgets.

| Area | Status |
|------|--------|
| Notes, notebooks, tags, wiki-links, history, trash | done |
| Full-text search + query language | done |
| Attachments, PDF text, OCR, audio, sketches | done |
| Tasks, RRULE recurrences, reminders, 20 templates | done |
| Import (.enex/Markdown/HTML/media), export (MD/JSON/ENEX/HTML/PDF), backups | done |
| #hashtag tags, Markdown paste/import, backup to OneDrive/iCloud/Google Drive/Dropbox folder | done |
| Shared notebooks: one notebook open on several computers, live-synced through a OneDrive/iCloud/Google Drive/Dropbox folder ([guide](docs/user/shared-notebooks.md)) | done |
| Security: XChaCha20-Poly1305, Argon2id, lock, auto-lock, sanitizer | done |
| Sync: Yjs CRDT, HLC, axum server, Postgres/S3 compose, offline queue | done |
| Sharing: public links, roles, presence, comments | done |
| Web clipper: MV3, 5 modes, loopback token/origin checks | done |
| Polish: onboarding, i18n/RTL, WCAG AA, DMG/MSI/EXE, updater | done |
| Optional AI assistant (off by default) | done |

### Verify

```bash
cargo test --workspace                  # 116 tests
node --test packages/ui-tokens/test     # 26 WCAG AA contrast tests
node --test apps/clipper/test           # 28 extractor + queue tests
cargo run -p jotly-bench --release      # section-2 budgets
```

## License
All dependencies are permissive (MIT, Apache-2.0, BSD, ISC, MPL-2.0, OFL). No GPL/AGPL code in the shipped client. See `THIRD_PARTY_LICENSES.md` (generated in CI).

## Repository layout

```
jotly/
  apps/
    desktop/        # Tauri app (src-tauri + SolidJS UI)
    clipper/        # browser extension (MV3)
    server/         # sync server (axum)
  crates/
    jotly-core/     # domain model, commands, business rules
    jotly-store/    # SQLite schema, migrations, repositories
    jotly-search/   # FTS5 indexing, query parser, ranking
    jotly-sync/     # CRDT + HLC sync protocol
    jotly-folder-sync/ # shared notebooks through a cloud-synced folder
    jotly-crypto/   # key management, per-note/library encryption
    jotly-ocr/      # platform OCR adapters (macOS Vision, Windows OCR)
    jotly-import/   # .enex, Markdown, HTML, plain text importers
    jotly-export/   # Markdown, HTML, PDF, .enex, JSON exporters
    jotly-ai/       # optional, provider-agnostic AI assistant (off by default)
  packages/
    ui-tokens/      # design tokens -> CSS variables (generated) + WCAG tests
    i18n/           # strings, pseudo-locale, RTL support
    editor/         # ProseMirror schema, extensions, Yjs binding
  tools/seed        # reference library generator
  bench/            # performance bench harness
  docs/
    adr/            # architecture decision records
    plans/          # per-phase plans
    user/           # user guide
    architecture.md
    security.md
    release.md
    self-hosting.md
```

## Prerequisites

- Rust stable (installed via rustup)
- Node.js 20+ with pnpm
- macOS: Xcode command line tools (for code signing/notarization)
- Windows: WiX toolset (MSI), NSIS (EXE), WebView2 bootstrapper

## Getting started

```bash
# Rust (from workspace root)
cd jotly
export CARGO_HOME=$PWD/.cargo RUSTUP_HOME=$PWD/.rustup
export PATH="$CARGO_HOME/bin:$PATH"

# Check everything compiles
cargo check --workspace

# Run tests
cargo test --workspace

# Seed a reference library for benchmarks
cargo run -p jotly-seed -- --output /tmp/jotly_bench.db --notes 10000 --attachments 2000

# Frontend
cd apps/desktop
pnpm install
pnpm dev        # Tauri dev mode
pnpm build      # frontend build for Tauri
```

## Phases

See `docs/plans/phase-0.md` through `docs/plans/phase-11.md`. Each phase ends with:
- App builds on both platforms
- All tests pass
- Phase acceptance criteria met
- CHANGELOG.md entry + updated docs

## Performance budgets

See `bench/README.md`. Reference machines: M1/M2 MacBook Air (8 GB) and mid-range Windows 11 x64 laptop (8 GB, SSD). Reference library: 10,000 notes, 2,000 attachments, 500 tags, 60 notebooks.

## Documentation

- `docs/architecture.md` — system architecture
- `docs/security.md` — threat model & security checklist
- `docs/release.md` — CI secrets and release process
- `docs/self-hosting.md` — sync server self-hosting (docker compose)
- `docs/adr/*` — architecture decision records
- `docs/user/` — user guide

## Third-party licenses

`THIRD_PARTY_LICENSES.md` is generated automatically in CI. Only permissive dependencies are allowed.
