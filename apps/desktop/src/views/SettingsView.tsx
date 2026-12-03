import { createSignal, For, Show, onMount } from 'solid-js';
import type { App } from '../stores/app';
import { errorMessage, isTauri } from '../lib/api';

export function SettingsView(props: { app: App }) {
  const app = props.app;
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
      const had = app.lockStatus().has_passphrase;
      setPass('');
      setMsg(had ? 'Library unlocked.' : 'Passphrase set. You can now encrypt notes.');
    } catch (e) {
      setMsg(errorMessage(e));
    }
  }

  async function doLock() {
    try {
      await app.lockLibrary();
      setMsg('Library locked.');
    } catch (e) {
      setMsg(errorMessage(e));
    }
  }

  async function refresh() {
    try {
      setBackups(await app.listBackups());
      setHash(await app.logicalDbHash());
    } catch (e) {
      setMsg(errorMessage(e));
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
      setMsg(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function onImportFile(input: HTMLInputElement) {
    const files = input.files;
    if (!files || files.length === 0) return;
    setBusy(true);
    try {
      let notes = 0, tags = 0, attachments = 0;
      const warnings: string[] = [];
      for (const file of Array.from(files)) {
        const xml = await file.text();
        // Evernote exports one notebook per .enex file; use its name as the notebook.
        const stem = file.name.replace(/\.enex$/i, '').trim() || 'Imported';
        const r = await app.importEnex(xml, stem);
        notes += r.notes; tags += r.tags; attachments += r.attachments;
        warnings.push(...(r.warnings ?? []));
      }
      setMsg(`Imported ${notes} note${notes === 1 ? '' : 's'}, ${tags} tag${tags === 1 ? '' : 's'}, ${attachments} attachment${attachments === 1 ? '' : 's'}.` + (warnings.length ? ` ${warnings.length} warning(s): ${warnings.slice(0, 3).join('; ')}` : ''));
      app.toast('Import complete', 'success');
    } catch (e) {
      setMsg(errorMessage(e));
    } finally {
      input.value = '';
      setBusy(false);
    }
  }

  async function doExportLibrary(format: 'json' | 'enex') {
    setBusy(true);
    try {
      const path = await app.exportLibrary(format);
      setMsg(`Library exported to ${path}`);
    } catch (e) {
      setMsg(errorMessage(e));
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
    <section class="view" aria-label="Settings">
      <div class="view-inner">
      <header class="mb-6">
        <h1 class="text-h1 font-700 mb-1">Settings</h1>
        <div class="text-sm text-fg-muted">Import, export, backups and library info.</div>
      </header>

      <section class="card mb-4">
        <div class="font-medium text-sm mb-2">Appearance</div>
        <div class="flex gap-2">
          <button class={`btn btn-sm ${app.theme() === 'dark' ? 'btn-primary' : 'btn-ghost'}`} onClick={() => app.setTheme('dark')}>Dark</button>
          <button class={`btn btn-sm ${app.theme() === 'light' ? 'btn-primary' : 'btn-ghost'}`} onClick={() => app.setTheme('light')}>Light</button>
        </div>
      </section>

      <Show when={msg()}>
        <div class="card mb-4 text-sm">{msg()}</div>
      </Show>

      <section class="card mb-4">
        <div class="font-medium text-sm mb-2">Security</div>
        <div class="text-caption text-fg-muted mb-2">
          {app.lockStatus().has_passphrase
            ? `A library passphrase is set. Encrypted notes are ${app.lockStatus().unlocked ? 'unlocked for this session' : 'locked'}.`
            : 'No library passphrase yet. Set one to encrypt notes or lock Jotly.'}{' '}
          Keys are derived locally with Argon2id and held only in memory while unlocked.
        </div>
        <div class="flex gap-2 items-center flex-wrap">
          <Show when={!app.lockStatus().unlocked}>
            <input class="input" style={{ width: '220px' }} type="password" placeholder={app.lockStatus().has_passphrase ? 'Passphrase' : 'New passphrase (6+ chars)'} value={pass()} onInput={(e) => setPass(e.currentTarget.value)} onKeyDown={(e) => { if (e.key === 'Enter') doUnlock(); }} />
            <button class="btn btn-sm btn-primary" onClick={doUnlock}>{app.lockStatus().has_passphrase ? 'Unlock' : 'Set passphrase'}</button>
          </Show>
          <Show when={app.lockStatus().unlocked}>
            <button class="btn btn-sm btn-ghost" onClick={doLock}>Lock now</button>
          </Show>
        </div>
        <Show when={app.lockStatus().has_passphrase}>
          <label class="flex items-center gap-2 text-sm mt-3">
            <input type="checkbox" checked={app.lockStatus().app_lock} onChange={(e) => app.setAppLock(e.currentTarget.checked).catch((err) => setMsg(errorMessage(err)))} />
            Lock Jotly at startup and after inactivity
          </label>
          <label class="flex items-center gap-2 text-sm mt-2">
            Auto-lock after
            <select class="input" style={{ width: '140px' }} value={String(app.lockStatus().auto_lock_secs)} onChange={(e) => app.setAutoLock(Number(e.currentTarget.value)).catch((err) => setMsg(errorMessage(err)))}>
              <option value="0">Never</option>
              <option value="300">5 minutes</option>
              <option value="600">10 minutes</option>
              <option value="900">15 minutes</option>
              <option value="1800">30 minutes</option>
              <option value="3600">1 hour</option>
            </select>
          </label>
        </Show>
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
          Import from Evernote (.enex)
          <input type="file" accept=".enex" multiple style={{ display: 'none' }}
                 onChange={(e) => onImportFile(e.currentTarget)} />
        </label>
        <div class="text-caption text-fg-muted mt-2">Each file becomes a notebook named after the file. Formatting, tags, checklists and attachments are kept. You can pick several files at once.</div>
      </section>

      <section class="card mb-4">
        <div class="font-medium text-sm mb-2">Export</div>
        <div class="flex gap-2">
          <button class="btn btn-sm btn-ghost" onClick={() => doExportLibrary('enex')} disabled={busy()}>Export all notes (.enex)</button>
          <button class="btn btn-sm btn-ghost" onClick={() => doExportLibrary('json')} disabled={busy()}>Export JSON backup</button>
        </div>
        <div class="text-caption text-fg-muted mt-2">
          {isTauri() ? 'Files are saved to Downloads/Jotly.' : 'Demo mode: exports are simulated. Run the desktop app to write real files.'}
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
      </div>
    </section>
  );
}
