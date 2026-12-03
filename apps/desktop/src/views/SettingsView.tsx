import { createSignal, For, Show, onMount } from 'solid-js';
import { useApp } from '../stores/app';

export function SettingsView({ app }: { app: ReturnType<typeof useApp> }) {
  const [backups, setBackups] = createSignal<{ path: string; created_at: string; size: number }[]>([]);
  const [hash, setHash] = createSignal('');
  const [msg, setMsg] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [pass, setPass] = createSignal('');
  const [ai, setAi] = createSignal<{ enabled: boolean; base_url: string; model: string; features: Record<string, boolean>; max_context_bytes: number } | null>(null);

  async function loadAi() {
    try { setAi(await app.aiGetSettings()); } catch { /* optional */ }
  }

  async function saveAi() {
    const cur = ai();
    if (!cur) return;
    await app.aiSetSettings(cur);
    setMsg('AI settings saved. Features are opt-in per action.');
  }


  async function doUnlock() {
    try {
      await app.unlockLibrary(pass());
      setPass('');
      setMsg('Library unlocked.');
    } catch (e) {
      setMsg(String(e));
    }
  }

  async function doLock() {
    try {
      await app.lockLibrary();
      setMsg('Library locked.');
    } catch (e) {
      setMsg(String(e));
    }
  }

  async function refresh() {
    try {
      setBackups(await app.listBackups());
      setHash(await app.logicalDbHash());
    } catch (e) {
      setMsg(String(e));
    }
  }

  onMount(() => { refresh(); loadAi(); });

  async function doBackup() {
    setBusy(true);
    try {
      const b = await app.createBackup();
      setMsg(`Backup written: ${b.path}`);
      await refresh();
    } catch (e) {
      setMsg(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onImportFile(files: FileList | null) {
    if (!files || files.length === 0) return;
    const file = files[0];
    const xml = await file.text();
    setBusy(true);
    try {
      const summary = await app.importEnex(xml);
      setMsg(`Imported ${summary.notes} notes, ${summary.tags} tags, ${summary.attachments} attachments.`);
      await app.loadNotes();
    } catch (e) {
      setMsg(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function doExportJson() {
    const path = prompt('Export JSON backup to path:', 'jotly-backup.json');
    if (!path) return;
    setBusy(true);
    try {
      await app.exportJsonBackup(path);
      setMsg(`Exported JSON backup to ${path}`);
    } catch (e) {
      setMsg(String(e));
    } finally {
      setBusy(false);
    }
  }

  function human(n: number) {
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
    return `${(n / 1024 / 1024).toFixed(1)} MB`;
  }

  return (
    <main class="flex flex-col h-full p-6 overflow-y-auto">
      <header class="mb-6">
        <h1 class="text-h1 font-700 mb-1">Settings</h1>
        <div class="text-sm text-fg-muted">Import, export, backups and library info.</div>
      </header>

      <Show when={msg()}>
        <div class="card mb-4 text-sm">{msg()}</div>
      </Show>

      <section class="card mb-4">
        <div class="font-medium text-sm mb-2">Security</div>
        <div class="text-caption text-fg-muted mb-2">
          The library is {app.locked() ? 'locked' : 'unlocked'}. Keys are derived locally with Argon2id
          and held only in memory while unlocked.
        </div>
        <div class="flex gap-2">
          <Show when={app.locked()}>
            <input class="input" type="password" placeholder="Passphrase" value={pass()} onInput={(e) => setPass(e.currentTarget.value)} />
            <button class="btn btn-sm btn-primary" onClick={doUnlock}>Unlock</button>
          </Show>
          <Show when={!app.locked()}>
            <button class="btn btn-sm btn-ghost" onClick={doLock}>Lock library</button>
          </Show>
          <button class="btn btn-sm btn-ghost" onClick={() => app.checkAutoLock()}>Check auto-lock</button>
        </div>
      </section>

      <Show when={ai()}>
        {(settings) => (
          <section class="card mb-4">
            <div class="font-medium text-sm mb-2">AI assistant (optional, off by default)</div>
            <div class="text-caption text-fg-muted mb-2">
              Bring your own provider — a local model endpoint or your own API key. Encrypted notes are never sent.
            </div>
            <label class="flex items-center gap-2 text-sm mb-2">
              <input type="checkbox" checked={settings().enabled}
                     onChange={(e) => setAi({ ...settings(), enabled: e.currentTarget.checked })} />
              Enable AI features
            </label>
            <div class="flex gap-2 mb-2">
              <input class="input" placeholder="http://localhost:11434/v1" value={settings().base_url}
                     onInput={(e) => setAi({ ...settings(), base_url: e.currentTarget.value })} />
              <input class="input" style={{ 'max-width': '160px' }} placeholder="model" value={settings().model}
                     onInput={(e) => setAi({ ...settings(), model: e.currentTarget.value })} />
            </div>
            <div class="flex flex-wrap gap-3 text-sm mb-2">
              {(['summarize', 'action_items', 'suggest_tags', 'ask_notes'] as const).map((f) => (
                <label class="flex items-center gap-1">
                  <input type="checkbox" checked={!!settings().features[f]}
                         onChange={(e) => setAi({ ...settings(), features: { ...settings().features, [f]: e.currentTarget.checked } })} />
                  {f.replace('_', ' ')}
                </label>
              ))}
            </div>
            <button class="btn btn-sm btn-primary" onClick={saveAi}>Save AI settings</button>
          </section>
        )}
      </Show>

      <section class="card mb-4">
        <div class="font-medium text-sm mb-2">Import</div>
        <label class="btn btn-sm btn-ghost" style={{ cursor: 'pointer' }}>
          Import from .enex file
          <input type="file" accept=".enex" style={{ display: 'none' }}
                 onChange={(e) => onImportFile(e.currentTarget.files)} />
        </label>
        <div class="text-caption text-fg-muted mt-2">Notes, tags and attachment metadata are preserved.</div>
      </section>

      <section class="card mb-4">
        <div class="font-medium text-sm mb-2">Export</div>
        <div class="flex gap-2">
          <button class="btn btn-sm btn-ghost" onClick={doExportJson} disabled={busy()}>Export JSON backup</button>
        </div>
      </section>

      <section class="card mb-4">
        <div class="flex items-center justify-between mb-2">
          <div class="font-medium text-sm">Backups</div>
          <button class="btn btn-sm btn-primary" onClick={doBackup} disabled={busy()}>Create backup</button>
        </div>
        <div class="text-caption text-fg-muted mb-2">Logical content hash: <code>{hash()}</code></div>
        <ul class="list-none divide-y divide-border">
          <For each={backups()}>
            {(b) => (
              <li class="p-2 text-sm flex items-center justify-between">
                <span>{b.created_at}</span>
                <span class="text-caption text-fg-muted">{human(b.size)}</span>
              </li>
            )}
          </For>
          <Show when={backups().length === 0}>
            <li class="p-2 text-sm text-fg-muted">No backups yet.</li>
          </Show>
        </ul>
      </section>
    </main>
  );
}
