# ADR 001: Tauri 2.x shell

## Status
Accepted

## Context
The brief requires small binaries and low memory, explicitly ruling out Electron and Chromium bundling.

## Decision
Use Tauri 2.x with the OS webview (WKWebView on macOS, WebView2 Evergreen on Windows).

## Consequences
- Small installer size (macOS .dmg ≤ 20 MB, Windows .msi/.exe ≤ 15 MB).
- Idle memory ≤ 150 MB target achievable.
- WebView2 must be detected/installed via Evergreen bootstrapper on Windows.
- Native OS capabilities accessed via Tauri commands and plugin allowlist.
