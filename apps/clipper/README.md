# Jotly Web Clipper

Manifest V3 browser extension that clips web content into Jotly.

## Load it

- **Chrome / Edge:** `chrome://extensions` → enable Developer mode → **Load unpacked** → select this `apps/clipper` directory.
- **Firefox:** `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on** → select `manifest.json`.
- **Safari:** package with `xcrun safari-web-extension-converter apps/clipper` (requires Xcode), then enable in Safari settings.

## Modes

| Mode | What it captures |
|------|------------------|
| Article | Simplified article body (Readability-style text-density extractor) |
| Full page | The whole page with boilerplate stripped |
| Selection | Only the current selection |
| Bookmark | Title + URL + meta description |
| Screenshot | The visible-area image (sent as an attachment) |

Images in article/full clips are fetched by the extension and sent as base64 so
the desktop/server store them locally — **no hotlinking**.

## Pairing with the desktop app

1. Open Jotly → **Settings → Web clipper**: note the port (usually 48613) and
   the pairing code (the first 8 characters of the per-install token). Both are
   saved in `clipper.json` in the app data folder and stay the same across
   restarts.
2. Open the extension's **Settings** page, enter the port and code, click **Pair**.
3. The extension stores the token in `chrome.storage.local`.

`/pair` also requires an extension `Origin`, and stops answering after 20 wrong
codes until the app restarts.

Every loopback request carries `X-Jotly-Token`; the desktop rejects requests
with a missing/invalid token (401) or a non-extension `Origin` (403).

## Delivery order

1. **Desktop** over the loopback channel (`127.0.0.1:<port>`).
2. **Sync server** if a server URL + token are configured.
3. **Offline queue** otherwise; flushed on startup, on a 1-minute alarm, and from
   Settings → *Flush queue*. Queued clips are never dropped on a failed send.

## Development / tests

```bash
node --test apps/clipper/test        # extractor (20 site shapes) + queue
```

The extension is buildless: plain ES modules, no bundler required.
