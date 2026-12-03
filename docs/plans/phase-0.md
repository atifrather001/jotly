# Phase 0 Plan: Foundations

## Scope
Monorepo scaffold, Tauri app boots on both OSes, design tokens package generating CSS variables, Inter bundled, light/dark/system themes, CI matrix building unsigned artifacts, seed + bench tools, ADRs for stack choices.

## Files / crates touched
- `jotly/Cargo.toml` — workspace root (all crates)
- `crates/jotly-core/` — domain model (done)
- `crates/jotly-store/` — SQLite schema + migrations (done)
- `crates/jotly-crypto/` — key management placeholder (done)
- `apps/desktop/src-tauri/` — Tauri 2 shell (done)
- `apps/desktop/` — SolidJS + Vite frontend (done)
- `packages/ui-tokens/` — tokens.json + generator + generated CSS (done)
- `tools/seed/` — reference library generator (done)
- `docs/plans/phase-0.md` — this file
- `docs/adr/001-tauri-shell.md`
- `docs/adr/002-solidjs-frontend.md`
- `docs/adr/003-sqlite-wal.md`
- `docs/architecture.md`
- `docs/security.md` (stub)
- `docs/release.md` (stub)
- `docs/self-hosting.md` (stub)

## Risks
- Tauri 2 + SolidJS + Vite wiring (frontendDist path).
- macOS code signing / notarization requires Apple Developer ID (Phase 10).
- WebView2 bootstrapper on Windows (Phase 10).

## Acceptance criteria
- Empty app cold-starts within budget (≤1.0s Apple Silicon, ≤1.5s Windows).
- Theme switch works (dark default, light, system).
- CI green on all targets (macos-14 arm64, macos-13 x64, windows-latest x64).
