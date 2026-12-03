# Phase 9 Plan: Web clipper

## Scope
Manifest V3 extension for Chrome/Edge/Firefox (+ Safari packaging), modes:
article (simplified), full page, selection, bookmark, screenshot. Talks to the
desktop app over a **loopback channel** (127.0.0.1 random port, pairing code +
per-install token, origin checked) when running; otherwise falls back to the sync
server if signed in; otherwise queues in extension storage. Stores `source_url`
and clip date. Clipped images are downloaded and stored as attachments (no
hotlinking).

## Files / crates touched
- `apps/clipper/manifest.json` — MV3 manifest (activeTab, scripting, storage,
  contextMenus, host permissions for image fetch).
- `apps/clipper/src/background.js` — service worker: clip orchestration,
  loopback discovery/pairing, server fallback, offline queue.
- `apps/clipper/src/extract.js` — self-contained Readability-style article
  extractor (text density heuristic) + full-page/selection helpers.
- `apps/clipper/src/queue.js` — persistent offline queue.
- `apps/clipper/src/popup.html|js|css` — mode picker, notebook/tags/comment.
- `apps/clipper/src/options.html|js` — pairing (code + token), server URL.
- `apps/clipper/test/*.test.mjs` — Node `node --test` unit tests.
- `apps/desktop/src-tauri/src/clipper.rs` — axum loopback server on
  127.0.0.1:0 with pairing token + origin allowlist; `/clip` creates a note and
  stores image attachments; `/pair` issues a one-time code.
- `docs/plans/phase-9.md`, `apps/clipper/README.md`.
- `CHANGELOG.md` — phase entry.

## Design
- The desktop binds `127.0.0.1:0` (OS-assigned port) and writes a small
  discovery file (`~/.jotly/clipper.json`: port + token). The extension reads
  the port via a native-ish discovery handshake: it probes a fixed port list
  then the discovery file is not readable from the extension sandbox, so the
  user pastes the pairing code (shown in Settings) once; thereafter the token is
  stored in `chrome.storage.local`.
- Every loopback request must carry `X-Jotly-Token` and an `Origin` of
  `chrome-extension://…`, `moz-extension://…`, or `safari-web-extension://…`.
  Missing/invalid token → 401; disallowed origin → 403.
- The extension fetches article images itself and sends base64 payloads; the
  desktop stores them via the content-addressed `BlobStore` (no hotlinking).

## Acceptance criteria
- 20 popular article sites produce clean notes (extractor unit-tested on a
  fixture set of 20 representative article HTML shapes).
- Loopback rejects requests without a valid token and from other origins.
