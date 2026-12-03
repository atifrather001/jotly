import { createSignal, For, Show } from 'solid-js';
import { useApp, type Share } from '../stores/app';

/**
 * Share dialog: create/revoke public read-only links with optional password and
 * expiry, and invite other Jotly users with a role.
 */
export function ShareDialog({ app, noteId, onClose }: { app: ReturnType<typeof useApp>; noteId: string; onClose: () => void }) {
  const [shares, setShares] = createSignal<Share[]>([]);
  const [password, setPassword] = createSignal('');
  const [expiryDays, setExpiryDays] = createSignal('');
  const [inviteEmail, setInviteEmail] = createSignal('');
  const [inviteRole, setInviteRole] = createSignal('view');
  const [msg, setMsg] = createSignal<string | null>(null);
  const [created, setCreated] = createSignal<string | null>(null);

  async function refresh() {
    setShares(await app.listShares(noteId));
  }
  void refresh();

  async function create() {
    const days = Number(expiryDays());
    const secs = days > 0 ? Math.round(days * 86400) : undefined;
    const s = await app.createShare('note', noteId, password() || undefined, secs);
    setCreated(s.token);
    setPassword('');
    setExpiryDays('');
    await refresh();
  }

  async function revoke(id: string) {
    await app.revokeShare(id);
    await refresh();
  }

  async function invite() {
    if (!inviteEmail().trim()) return;
    await app.grantAccess('note', noteId, inviteEmail().trim(), inviteRole());
    setMsg(`Invitation queued for ${inviteEmail()} (${inviteRole()}).`);
    setInviteEmail('');
  }

  return (
    <div class="modal-overlay" onClick={onClose}>
      <div class="glass-panel p-6" style={{ width: '440px', margin: '12vh auto 0' }} onClick={(e) => e.stopPropagation()}>
        <div class="font-medium mb-3">Share note</div>

        <div class="text-sm text-fg-muted mb-2">Public read-only link</div>
        <div class="flex gap-2 mb-2">
          <input class="input" type="password" placeholder="Optional password" value={password()} onInput={(e) => setPassword(e.currentTarget.value)} />
          <input class="input" type="number" placeholder="Expires (days)" value={expiryDays()} onInput={(e) => setExpiryDays(e.currentTarget.value)} style={{ 'max-width': '120px' }} />
          <button class="btn btn-sm btn-primary" onClick={create}>Create link</button>
        </div>
        <Show when={created()}>
          <div class="text-caption text-fg-muted mb-2">
            Link token: <code>{created()}</code>
          </div>
        </Show>

        <ul class="list-none divide-y divide-border mb-3">
          <For each={shares()}>
            {(s) => (
              <li class="p-2 text-sm flex items-center justify-between">
                <span>{s.token.slice(0, 10)}… {s.password_protected ? '🔒' : ''} {s.revoked ? '(revoked)' : ''}</span>
                <Show when={!s.revoked}>
                  <button class="btn btn-sm btn-ghost" onClick={() => revoke(s.id)}>Revoke</button>
                </Show>
              </li>
            )}
          </For>
          <Show when={shares().length === 0}>
            <li class="p-2 text-sm text-fg-muted">No links yet.</li>
          </Show>
        </ul>

        <div class="text-sm text-fg-muted mb-2">Invite a Jotly user</div>
        <div class="flex gap-2 mb-3">
          <input class="input" placeholder="email@example.com" value={inviteEmail()} onInput={(e) => setInviteEmail(e.currentTarget.value)} />
          <select class="input" style={{ 'max-width': '110px' }} value={inviteRole()} onChange={(e) => setInviteRole(e.currentTarget.value)}>
            <option value="view">View</option>
            <option value="comment">Comment</option>
            <option value="edit">Edit</option>
          </select>
          <button class="btn btn-sm btn-ghost" onClick={invite}>Invite</button>
        </div>

        <Show when={msg()}>
          <div class="text-caption text-fg-muted mb-2">{msg()}</div>
        </Show>

        <div class="flex justify-end gap-2 mt-3">
          <button class="btn btn-sm btn-ghost" onClick={onClose}>Close</button>
        </div>
      </div>
    </div>
  );
}
