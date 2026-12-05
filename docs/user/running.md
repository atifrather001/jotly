# Running and checking Jotly

## Prerequisites

| Tool | Version | Notes |
|------|---------|-------|
| Rust | 1.80+ | `rustup` toolchain |
| Node.js | 20+ | for the UI build |
| Xcode CLT (macOS) | any recent | Tauri's WebKit + codesign |
| WebView2 (Windows) | preinstalled on 10/11 | Tauri uses the OS WebView |

## One-time setup

```bash
cd apps/desktop
npm install          # installs the UI deps (@tauri-apps/api, solid-js, vite…)
```

## Run in development

**Option A — Tauri CLI (hot reload):**

```bash
cargo install tauri-cli --version "^2" --locked   # once
cd apps/desktop/src-tauri
cargo tauri dev
```

This starts Vite on `http://localhost:5173` and opens the native window with
hot reload.

**Option B — build the UI and run the binary (what CI does):**

```bash
cd apps/desktop && npm run build                  # writes apps/desktop/dist
cd ../..
cargo build -p jotly-desktop --features custom-protocol   # embeds dist into the binary
./target/debug/jotly-desktop
```

Without `--features custom-protocol`, a plain `cargo build` produces a *dev*
binary that loads the UI from the Vite dev server at `http://localhost:5173`.
In that case run `npm run dev` in `apps/desktop` first, or the window stays
blank. Release builds use the same flag:
`cargo build -p jotly-desktop --release --features custom-protocol`.

**Option C — UI only, in a browser (demo mode):** `cd apps/desktop && npm run dev`
and open `http://localhost:5173`. Without the Tauri backend the app uses an
in-browser demo store (saved to localStorage), which is handy for UI work.

## What "working" looks like

- The **onboarding** window appears (3 steps: theme → notebook → start).
- After finishing, the sidebar shows Home / Notes / Tasks / Search / Trash /
  Settings and your notebooks.
- Creating a note persists it; quitting and relaunching shows it again.
- The tray icon (menu bar) offers New note / New task / Quick capture / Quit.

## Check it from the terminal

```bash
# 1. Unit tests (Rust)
cargo test --workspace                 # 113 tests

# 2. Design-system contrast (WCAG 2.2 AA)
node --test packages/ui-tokens/test    # 26 tests

# 3. Clipper extractor + offline queue
node --test apps/clipper/test          # 28 tests

# 4. UI typecheck
cd apps/desktop && npm run typecheck   # 0 errors

# 5. Performance budgets (10k-note seed)
cargo run -p jotly-bench --release     # writes bench/report.json
```

## Check the running app

The desktop opens a loopback channel for the web clipper on a random port; the
startup log prints it:

```bash
RUST_LOG=info ./target/debug/jotly-desktop
# ... web clipper loopback on 127.0.0.1:62578

curl http://127.0.0.1:62578/health
# {"ok":true,"service":"jotly-clipper"}

# Missing token -> 401; non-extension origin -> 403
curl -o /dev/null -w "%{http_code}\n" -X POST http://127.0.0.1:62578/clip \
  -H 'Origin: chrome-extension://abc' -H 'Content-Type: application/json' \
  -d '{"mode":"article","title":"t","url":"https://e/x","text":"b"}'
```

Inspect the database:

```bash
# macOS
sqlite3 "$HOME/Library/Application Support/com.nexasecureai.jotly/jotly.db" \
  "select count(*) from notes; select count(*) from templates;"
# Windows
# %APPDATA%\com.nexasecureai.jotly\jotly.db
```

## Build installers

```bash
cd apps/desktop
npm run build
cd src-tauri
cargo tauri build            # DMG on macOS, MSI + NSIS EXE on Windows
```

Bundling with `createUpdaterArtifacts` requires the updater signing key; see
[docs/release.md](../release.md). For a quick local bundle use
`cargo tauri build --no-bundle`, or set the env vars described there.

## Troubleshooting

| Symptom | Fix |
|---------|-----|
| `pnpm: command not found` | The config now uses `npm`; run `npm install` in `apps/desktop` |
| Blank window | Re-run `npm run build` (the binary embeds `dist` at compile time) |
| `PluginInitialization("log", …)` | Remove the `plugins.log` block from `tauri.conf.json` (the log plugin takes no config in this version) |
| Port already in use | The clipper port is random per launch; nothing to configure |
