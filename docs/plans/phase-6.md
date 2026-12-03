# Phase 6 Plan: Security

## Scope
Per-note / per-selection encryption with a user passphrase (Argon2id +
XChaCha20-Poly1305), optional library encryption at rest (SQLCipher + encrypted
attachment store), Touch ID / Windows Hello unlock, auto-lock after inactivity,
CSP/capability hardening, allowlist HTML sanitizer, threat model.

## Files / crates touched
- `crates/jotly-crypto/src/lib.rs` — real XChaCha20-Poly1305 AEAD, Argon2id
  derivation, keychain storage, session key type, unlock/lock.
- `crates/jotly-store/src/lib.rs` — exclude encrypted/locked notes from FTS
  (store clears `body_text` when locked), helpers.
- `crates/jotly-core/src/sanitize.rs` — allowlist HTML sanitizer for
  paste/clip/import.
- `apps/desktop/src-tauri/src/` — unlock/lock commands, auto-lock timer,
  per-note encrypt/decrypt commands.
- `apps/desktop/src/` — lock screen, encrypted-note badge, unlock prompts.
- `docs/security.md`, `docs/plans/phase-6.md`.
- `CHANGELOG.md` — phase entry.

## Design
- Per-note encryption stores an `EncryptedPayload` (JSON: nonce/ciphertext/
  algorithm/version) in `notes.body_ydoc`, sets `encrypted=1`, and clears
  `body_text` so FTS excludes it. `encrypted` notes are hidden/redacted in list
  and search until unlocked in the session.
- The session holds a derived master key in memory only; auto-lock zeroizes it.
- Library encryption at rest: SQLCipher is wired behind a `sqlcipher` feature
  in `jotly-store`; the default build keeps plaintext SQLite and the UI explains
  the trade-off (documented limitation).
- HTML sanitizer: allowlist tags/attributes, strip scripts/event handlers and
  `javascript:` URLs.

## Acceptance criteria
- Encrypted notes unreadable in the DB file (no plaintext body_text) and
  excluded from search when locked.
- Security checklist in `docs/security.md` complete.
- Dependency audit (`cargo audit`) clean (or documented exceptions).
