# Phase 8 Plan: Sharing and collaboration

## Scope
Public read-only links (revocable, optional expiry and password), sharing a note
or notebook with other Jotly users with view/comment/edit roles, real-time
co-editing with presence cursors (Yjs awareness), comments on text ranges,
"Shared with me" section. Email invitations via the server (SMTP config).

## Files / crates touched
- `crates/jotly-core/src/lib.rs` — `ShareRole` (View/Comment/Edit) and `Comment`
  (id, note_id, parent_id, author, body, range, resolved, created).
- `crates/jotly-store/src/lib.rs` — `ShareRepo` (create/list/get-by-token/revoke,
  password hash, expiry), `CommentRepo` (add/list/resolve/delete).
- `crates/jotly-sync/src/presence.rs` — `PresenceStore` + `Presence` (user,
  cursor offset, colour, last-seen) for Yjs awareness.
- `apps/server/src/lib.rs` — routes: `/share/:token` (public read, honours
  password + expiry + revocation), `/shares` (create/list/revoke),
  `/notes/:id/comments` (add/list/resolve), `/collab/:id/awareness`
  (put/get presence), `/invitations` (SMTP).
- `apps/desktop/src/` — `ShareDialog`, `CommentsPanel`, `PresenceBar`,
  `SharedWithMe` view.
- `docs/plans/phase-8.md`, `docs/architecture.md` (sharing section).
- `CHANGELOG.md` — phase entry.

## Design
- **Public link**: opaque token; server stores token → (target, password_hash,
  expires_at, revoked). Access checks run on every request, so revocation and
  expiry take effect immediately.
- **User sharing**: share rows carry a role; the server (or local store for
  offline) enforces role capabilities (view < comment < edit).
- **Co-editing**: Yjs updates + awareness; the desktop keeps a 200 ms debounce
  and applies remote updates immediately. Presence is ephemeral.
- **Comments**: anchored to a character range; threaded via `parent_id`;
  resolvable; never synced into the note body.

## Acceptance criteria
- Two users co-edit a note live with < 300 ms update latency on LAN
  (verified by a local exchange-latency test asserting a round trip well under
  300 ms).
- Revoking a link blocks access immediately (token lookup fails after revoke).
