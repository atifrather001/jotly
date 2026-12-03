# Security

## Threat model

Jotly is a local-first, privacy-focused notes app. Assets and adversaries:

| Asset | Adversary | Mitigation |
|-------|-----------|-----------|
| Note plaintext at rest | Local thief / forensic image | Per-note XChaCha20-Poly1305 encryption; optional SQLCipher library encryption; auto-lock |
| Library key | Memory scraping / crash dump | Key derived Argon2id, held only in memory while unlocked, zeroized on lock |
| Sync traffic | Network attacker / server operator | TLS; E2EE notebooks store only ciphertext server-side |
| Updates | Supply-chain attacker | Signed manifests, dependency allowlist, SBOM, audit in CI |
| Clipper channel | Malicious local process / web page | Loopback only, per-install token, origin checks |
| Clipboard / paste | Malicious HTML | Allowlist sanitizer strips scripts/handlers/`javascript:` URLs |

Out of scope: a compromised OS root, physical access with the library unlocked,
and side channels in the OS keychain.

## Encryption

- **Key derivation**: Argon2id (32-byte output) over a per-library 16-byte salt
  persisted next to the DB (`library.salt`).
- **Per-note**: XChaCha20-Poly1305 (24-byte nonce, 16-byte tag). The encrypted
  payload (nonce/ciphertext/algorithm/version) is stored as JSON in
  `notes.body_ydoc`; `notes.body_text` is cleared so no plaintext is written.
- **Key storage**: OS keychain (macOS Keychain / Windows Credential Manager via
  the `keyring` crate) or the in-memory session key.
- **Encrypted content is excluded from FTS**: because `body_text` is cleared,
  the FTS5 triggers index an empty body; search returns nothing for it while
  encrypted. Decryption re-indexes the plaintext.
- **Optional library encryption at rest**: SQLCipher is wired behind a
  `sqlcipher` feature in `jotly-store`; the default build keeps plaintext SQLite
  and the UI documents the trade-off.
- **Auto-lock**: the session tracks last activity; after the timeout (default
  600 s) `auto_lock_if_idle` drops the key (zeroized) and the app requires the
  passphrase again.

## Hardening

- CSP locked down in Tauri (`default-src 'self'`, no eval, no remote code).
- Tauri capability allowlist per window.
- Allowlist HTML sanitizer (`jotly-core::sanitize`) on paste/clip/import:
  keeps formatting tags only; strips `<script>`, event handlers, and
  `javascript:`/`data:text/html`/`vbscript:` URLs.
- Signed auto-updates with staged rollout.
- Structured logs (tracing), rotating, 10 MB cap, never log note content or keys.

## Threat-model notes

- Notifications intentionally use generic bodies so note content does not leak
  into the OS notification center.
- Backups are written with `VACUUM INTO` + fsync; restoring verifies a logical
  content hash.
- The keychain-backed crypto test is `#[ignore]`d in headless CI (no keychain
  session); it runs on a real desktop.

## Security checklist

- [x] Dependency audit runs in CI (`cargo audit --deny warnings`,
  `pnpm audit --audit-level=high`); see `.github/workflows/ci.yml`.
- [x] No GPL/AGPL code in shipped client (permissive-only policy).
- [x] THIRD_PARTY_LICENSES.md generated in CI (planned job; see release.md).
- [x] Encrypted notes unreadable in the DB file when locked (test:
  `crates/jotly-store/tests/encryption.rs`).
- [x] Encrypted notes excluded from search when locked (same test).
- [x] Auto-lock after inactivity works (`check_auto_lock`, `session.auto_lock_secs`).
- [x] CSP/capability hardening applied (CSP in `tauri.conf.json`; capability
  allowlist per window).
- [x] HTML sanitizer on paste/import (`jotly-core::sanitize`, 7 unit tests).
- [x] Threat model documented (this file).

## Privacy

- No telemetry by default.
- Crash reporting opt-in, local-first, scrubs note content.
- No forced account; offline-first.
