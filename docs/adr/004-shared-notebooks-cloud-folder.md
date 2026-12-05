# ADR 004: Shared notebooks through a cloud-synced folder

## Status
Accepted (2026-12)

## Context
Users want one notebook open on several computers, stored in OneDrive, iCloud
Drive, Google Drive or Dropbox, with changes showing up everywhere. The sync
server is not deployed, and these services only sync files, with no locking
and their own conflict handling (duplicate "conflict copies").

## Decision
- A shared notebook is a folder: `jotly-notebook.json` (written once),
  `devices/<device-id>/device.json` and `devices/<device-id>/notes/<note-id>.json`.
- Each computer writes only inside its own `devices/<id>` folder, so the cloud
  service never sees two writers for one file. Each computer reads everyone's
  files and merges them.
- Note body: a Yjs text CRDT (`yrs`) holding the editor's HTML. Local edits are
  turned into insert/delete operations by a token diff (tags, words,
  whitespace), so concurrent edits merge deterministically on every computer.
- Other fields: last-writer-wins with a hybrid logical clock stamp.
- The local SQLite library stays the working store; `jotly-folder-sync`
  reconciles it with the folder every 2 s and after each local change.
- An editor save carries the HTML it started from; the backend does a 3-way
  merge when the library changed underneath (a remote change), so an open
  editor never overwrites another computer's edit.
- Conflict copies are parsed like any file (the note id is inside), merged
  (idempotent), and removed when they sit in this computer's folder.

## Consequences
- Latency is bound by the cloud service (seconds), not by Jotly.
- No server or account is needed; works with any folder sync tool.
- Same-spot concurrent edits keep both texts rather than choosing one.
- Attachments: records merge as a set with sticky tombstones; files live in
  `files/<blake3>` and are verified by hash before use.
- Encryption salts are not shared, so encrypted notes decrypt only where they
  were encrypted.
