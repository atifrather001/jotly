import { createSignal, For, Show, onMount } from 'solid-js';
import type { App } from '../stores/app';
import { call, errorMessage, isTauri } from '../lib/api';
import type { CloudBackupConfig } from '../stores/app';
import { SharedStatus } from '../components/SharedNotebookDialog';
import { getHashtagMode, setHashtagMode, type HashtagMode } from '../lib/markdown';

export function SettingsView(props: { app: App }) {
  const app = props.app;
  const [backups, setBackups] = createSignal<{ path: string; created_at: string; size: number }[]>([]);
  const [hash, setHash] = createSignal('');
  const [msg, setMsg] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [hashMode, setHashMode] = createSignal<HashtagMode>(getHashtagMode());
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

  // ── Cloud folder backup ──
  const [cloud, setCloud] = createSignal<CloudBackupConfig | null>(null);
  const [cloudFolders, setCloudFolders] = createSignal<{ name: string; path: string }[]>([]);
  const [snapshots, setSnapshots] = createSignal<{ path: string; modified: string; size: number }[]>([]);
  const [cloudStatus, setCloudStatus] = createSignal<{ newer_from: { device_name: string; at: string } | null } | null>(null);
  const [folderInput, setFolderInput] = createSignal('');

  async function loadCloud() {
    if (!isTauri()) return;
    try {
      const cfg = await app.getCloudBackup();
      setCloud(cfg);
      setCloudStatus(await app.cloudBackupStatus());
      setFolderInput(cfg.folder ?? '');
      setCloudFolders(await app.detectCloudFolders());
      setSnapshots(await app.listCloudSnapshots());
    } catch (e) {
      setMsg(errorMessage(e));
    }
  }

  async function saveCloud(patch: Partial<CloudBackupConfig>) {
    const cur = cloud() ?? { folder: null, interval_minutes: 15, include_markdown: true, last_run: null, last_error: null };
    const next = { ...cur, ...patch };
    try {
      setCloud(await app.setCloudBackup(next.folder, next.interval_minutes, next.include_markdown));
      setSnapshots(await app.listCloudSnapshots());
      if (patch.folder !== undefined) app.toast(next.folder ? 'Backup folder saved' : 'Cloud backup turned off', 'success');
    } catch (e) {
      setMsg(errorMessage(e));
    }
  }

  async function backupNow(force = false) {
    setBusy(true);
    try {
      const r = await app.runCloudBackup(force);
      app.toast(`Backed up ${r.notes} notes`, 'success');
      await loadCloud();
    } catch (e) {
      const m = errorMessage(e);
      if (m.includes('OTHER_DEVICE:')) {
        const [who, at] = m.slice(m.indexOf('OTHER_DEVICE:') + 13).split('|');
        setBusy(false);
        const ok = await app.confirmAction('Replace the notes from ' + who + '?', {
          message: `${who} saved newer notes to this folder (${new Date(at).toLocaleString()}). Backing up now replaces them with this computer's notes. Their copy stays in the history folder. To keep their notes instead, press Cancel and use "Restore latest".`,
          confirmLabel: 'Back up anyway',
          danger: true,
        });
        if (ok) await backupNow(true);
        else await loadCloud();
        return;
      }
      setMsg(m);
      await loadCloud();
    } finally {
      setBusy(false);
    }
  }

  async function restoreSnapshot(path: string) {
    const ok = await app.confirmAction('Restore this backup?', {
      message: 'This replaces every note on this computer with the backup. Your current library is saved first as a local backup.',
      confirmLabel: 'Restore',
      danger: true,
    });
    if (!ok) return;
    try {
      await app.restoreCloudSnapshot(path);
      app.toast('Library restored', 'success');
      await refresh();
      await loadCloud();
    } catch (e) {
      setMsg(errorMessage(e));
    }
  }

  onMount(() => { refresh(); loadAi(); loadCloud(); });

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

  async function onImportMarkdown(input: HTMLInputElement, asFolder: boolean) {
    const files = Array.from(input.files ?? []).filter((f) => /\.(md|markdown|mdown|txt)$/i.test(f.name));
    if (files.length === 0) {
      input.value = '';
      setMsg('No Markdown (.md) files found.');
      return;
    }
    setBusy(true);
    try {
      const payload = [] as { name: string; text: string; folder?: string }[];
      for (const f of files) {
        // In folder mode each sub-folder becomes a notebook ("Folder/Sub/note.md" -> "Sub").
        const rel = (f as File & { webkitRelativePath?: string }).webkitRelativePath || '';
        const parts = rel.split('/').filter(Boolean);
        const folder = asFolder && parts.length >= 2 ? parts[parts.length - 2] : undefined;
        payload.push({ name: f.name, text: await f.text(), folder });
      }
      const r = await app.importMarkdownFiles(payload);
      setMsg(`Imported ${r.imported} Markdown note${r.imported === 1 ? '' : 's'}.` + (r.failed.length ? ` ${r.failed.length} failed: ${r.failed.slice(0, 3).join('; ')}` : ''));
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

  const [clipper, setClipper] = createSignal<{ running: boolean; port: number | null; pairing_code: string | null } | null>(null);
  onMount(async () => {
    try {
      setClipper(await call('clipper_info'));
    } catch {
      setClipper({ running: false, port: null, pairing_code: null });
    }
  });
  type ClaudeInfo = {
    snippet: string;
    config_path: string | null;
    config_paths: string[];
    claude_found: boolean;
    added: boolean;
    warning: string | null;
    last_used: string | null;
    claude_log: string | null;
  };
  const [claude, setClaude] = createSignal<ClaudeInfo | null>(null);
  const [showSnippet, setShowSnippet] = createSignal(false);
  const [showClaudeLog, setShowClaudeLog] = createSignal(false);
  const loadClaude = async () => {
    try {
      setClaude(await call('claude_connector_info'));
    } catch {
      setClaude(null);
    }
  };
  onMount(loadClaude);
  const addToClaude = async () => {
    try {
      await call('claude_connector_add');
      app.toast('Jotly added to Claude Desktop. Quit and reopen Claude Desktop to use it.', 'success');
      await loadClaude();
    } catch (e) {
      app.toast(errorMessage(e), 'error');
    }
  };
  const copyText = async (text: string, what: string) => {
    try {
      await navigator.clipboard.writeText(text);
      app.toast(`${what} copied`, 'success');
    } catch {
      app.toast(`Couldn't copy the ${what.toLowerCase()}`, 'error');
    }
  };

  return (
    <section class="view" aria-label="Settings">
      <div class="view-inner">
      <header class="mb-6">
        <h1 class="text-h1 font-700 mb-1">Settings</h1>
        <div class="text-sm text-fg-muted">Import, export, backups and library info.</div>
      </header>

      <section class="card mb-4">
        <div class="flex items-center justify-between mb-2">
          <div class="font-medium text-sm">Hashtags</div>
          <button class="btn btn-sm btn-ghost" onClick={() => app.openAbout()}>About Jotly</button>
        </div>
        <label class="flex items-center gap-2 text-sm">
          Turn #words into tags
          <select class="input" style={{ width: '260px' }} value={hashMode()} onChange={(e) => { const m = e.currentTarget.value as HashtagMode; setHashtagMode(m); setHashMode(m); app.toast('Hashtag setting saved', 'success'); }}>
            <option value="firstLine">Only in the line under the title</option>
            <option value="anywhere">Anywhere in the note</option>
            <option value="off">Never</option>
          </select>
        </label>
        <div class="text-caption text-fg-muted mt-2">
          With the default, type tags like <code>#work #ideas</code> on the first line under the title. A # anywhere else stays normal text, so Markdown such as <code># Heading</code> or <code>#1</code> is left alone. Code is never tagged.
        </div>
      </section>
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
        <div class="flex gap-2 mt-3 flex-wrap">
          <label class="btn btn-sm btn-ghost" style={{ cursor: 'pointer' }}>
            Import Markdown files (.md)
            <input type="file" accept=".md,.markdown,.mdown,.txt" multiple style={{ display: 'none' }}
                   onChange={(e) => onImportMarkdown(e.currentTarget, false)} />
          </label>
          <label class="btn btn-sm btn-ghost" style={{ cursor: 'pointer' }}>
            Import Markdown folder
            <input type="file" multiple style={{ display: 'none' }}
                   ref={(el) => { el.setAttribute('webkitdirectory', ''); el.setAttribute('directory', ''); }}
                   onChange={(e) => onImportMarkdown(e.currentTarget, true)} />
          </label>
        </div>
        <div class="text-caption text-fg-muted mt-2">Works with Obsidian, Bear, Joplin and Notion exports. The first # heading or front-matter title becomes the note title; front-matter tags and #hashtags become tags. Files go into "Imported Markdown"; in folder mode each folder becomes a notebook. Local images referenced by relative paths are not copied.</div>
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
          <div class="font-medium text-sm">Shared notebooks</div>
          <Show when={isTauri()}>
            <button class="btn btn-sm btn-ghost" onClick={() => app.setSharedDialog({ mode: 'open' })}>Open shared notebook…</button>
          </Show>
        </div>
        <Show when={isTauri()} fallback={<div class="text-caption text-fg-muted">Demo mode: shared notebooks need the desktop app.</div>}>
          <div class="text-caption text-fg-muted mb-2">
            Keep a notebook in OneDrive, iCloud Drive, Google Drive or Dropbox and open it in Jotly on several computers at once. Edits sync both ways while the app is open,
            and edits made at the same time are merged. To share a notebook, point at it in the sidebar and click the cloud icon.
          </div>
          <For each={app.sharedNotebooks()} fallback={<div class="text-sm text-fg-muted">No shared notebooks on this computer yet.</div>}>
            {(info) => (
              <div class="card mb-2" style={{ padding: '10px 12px' }}>
                <div class="text-sm mb-1" style={{ 'font-weight': 600 }}>{info.notebook_name}</div>
                <SharedStatus app={app} info={info} />
              </div>
            )}
          </For>
        </Show>
      </section>

      <section class="card mb-4">
        <div class="flex items-center justify-between mb-2">
          <div class="font-medium text-sm">Cloud backup</div>
          <Show when={cloud()?.folder}>
            <button class="btn btn-sm btn-primary" onClick={() => backupNow()} disabled={busy()}>Back up now</button>
          </Show>
        </div>
        <Show when={isTauri()} fallback={<div class="text-caption text-fg-muted">Demo mode: cloud backup needs the desktop app.</div>}>
          <div class="text-caption text-fg-muted mb-2">
            Pick a folder that OneDrive, iCloud Drive, Google Drive or Dropbox syncs. Jotly copies a snapshot of your library there on a schedule, so it reaches the cloud automatically.
          </div>
          <Show when={cloudFolders().length > 0}>
            <div class="flex flex-wrap gap-2 mb-2">
              <For each={cloudFolders()}>
                {(f) => (
                  <button class="btn btn-sm btn-ghost" title={f.path} onClick={() => { setFolderInput(f.path); saveCloud({ folder: f.path }); }}>
                    Use {f.name}
                  </button>
                )}
              </For>
            </div>
          </Show>
          <div class="flex gap-2 mb-2">
            <input class="input flex-1" placeholder="Folder path, e.g. C:\Users\you\OneDrive" value={folderInput()} onInput={(e) => setFolderInput(e.currentTarget.value)} />
            <button class="btn btn-sm btn-ghost" onClick={() => saveCloud({ folder: folderInput().trim() || null })}>Save folder</button>
            <Show when={cloud()?.folder}>
              <button class="btn btn-sm btn-ghost" onClick={() => { setFolderInput(''); saveCloud({ folder: null }); }}>Turn off</button>
            </Show>
          </div>
          <div class="flex items-center gap-4 mb-2 text-sm">
            <label class="flex items-center gap-2">
              Back up every
              <select class="input" style={{ width: '140px' }} value={String(cloud()?.interval_minutes ?? 15)} onChange={(e) => saveCloud({ interval_minutes: Number(e.currentTarget.value) })}>
                <option value="0">Manual only</option>
                <option value="5">5 minutes</option>
                <option value="15">15 minutes</option>
                <option value="30">30 minutes</option>
                <option value="60">1 hour</option>
                <option value="120">2 hours</option>
                <option value="360">6 hours</option>
                <option value="600">10 hours</option>
                <option value="1440">24 hours</option>
              </select>
            </label>
            <label class="flex items-center gap-2">
              <input type="checkbox" checked={cloud()?.include_markdown ?? true} onChange={(e) => saveCloud({ include_markdown: e.currentTarget.checked })} />
              Also save Markdown copies of notes
            </label>
          </div>
          <Show when={cloud()?.folder}>
            <div class="text-caption text-fg-muted mb-1">
              Folder: <code>{cloud()?.folder}</code>
              {' · '}Last backup: {cloud()?.last_run ? new Date(cloud()!.last_run!).toLocaleString() : 'not yet'}
            </div>
          </Show>
          <Show when={cloudStatus()?.newer_from}>
            {(nf) => (
              <div class="card mb-2" style={{ 'border-color': 'var(--accent-text)', padding: '10px 12px' }}>
                <div class="text-sm mb-2">
                  <strong>{nf().device_name}</strong> saved newer notes to this folder on {new Date(nf().at).toLocaleString()}.
                  Restore them to continue where you left off. This computer's current notes are kept as a local backup first.
                </div>
                <button class="btn btn-sm btn-primary" disabled={!snapshots().length} onClick={() => snapshots()[0] && restoreSnapshot(snapshots()[0].path)}>Restore latest</button>
              </div>
            )}
          </Show>
          <Show when={cloud()?.last_error && !cloudStatus()?.newer_from}>
            <div class="text-caption mb-1" style={{ color: 'var(--danger, #c0392b)' }}>Last error: {cloud()?.last_error}</div>
          </Show>
          <Show when={snapshots().length > 0}>
            <div class="font-medium text-sm mt-3 mb-1">Snapshots in the backup folder</div>
            <ul class="list-none divide-y divide-border">
              <For each={snapshots()}>
                {(s) => (
                  <li class="p-2 text-sm flex items-center justify-between gap-2">
                    <span>{new Date(s.modified).toLocaleString()}</span>
                    <span class="text-caption text-fg-muted">{human(s.size)}</span>
                    <button class="btn btn-sm btn-ghost" onClick={() => restoreSnapshot(s.path)}>Restore</button>
                  </li>
                )}
              </For>
            </ul>
          </Show>
          <div class="text-caption text-fg-muted mt-2">
            Your live library stays on this computer; snapshots go to the cloud folder on your schedule and whenever you quit Jotly. Encrypted notes stay encrypted in snapshots and are left out of the Markdown copies. To use another Windows PC or Mac, install Jotly there, point it at the same folder and press Restore latest. Use one computer at a time: Jotly won't let one computer overwrite newer notes from another without asking.
          </div>
        </Show>
      </section>

      <section class="card mb-4" aria-label="Web clipper">
        <div class="font-medium text-sm mb-2">Web clipper</div>
        <Show
          when={clipper()?.running}
          fallback={
            <div class="text-sm text-fg-muted">
              {isTauri() ? "The web clipper isn't running. Restart Jotly to try again." : 'Demo mode: the web clipper needs the desktop app.'}
            </div>
          }
        >
          <div class="text-caption text-fg-muted mb-2">
            Save web pages to Jotly with the Jotly Web Clipper browser extension. Open the extension's Settings page, enter this port and pairing code, and click Pair. You only need to do this once.
          </div>
          <div class="flex items-center gap-2 text-sm mb-1">
            <span style={{ width: '110px' }}>Port</span>
            <code>{clipper()?.port}</code>
            <button class="btn btn-sm btn-ghost" onClick={() => copyText(String(clipper()?.port ?? ''), 'Port')}>Copy</button>
          </div>
          <div class="flex items-center gap-2 text-sm mb-2">
            <span style={{ width: '110px' }}>Pairing code</span>
            <code>{clipper()?.pairing_code}</code>
            <button class="btn btn-sm btn-ghost" onClick={() => copyText(clipper()?.pairing_code ?? '', 'Pairing code')}>Copy</button>
          </div>
          <div class="text-caption text-fg-muted">
            Both stay the same when Jotly restarts. Jotly only accepts clips from browser extensions on this computer; nothing is reachable from the network.
          </div>
        </Show>
      </section>

      <section class="card mb-4" aria-label="Claude">
        <div class="font-medium text-sm mb-2">Claude</div>
        <Show
          when={isTauri() && claude()}
          fallback={<div class="text-sm text-fg-muted">Demo mode: connecting Claude needs the desktop app.</div>}
        >
          <div class="text-caption text-fg-muted mb-2">
            Let Claude save notes to Jotly. After you connect, ask Claude Desktop things like "save this to Jotly in my Work notebook". Jotly needs to be open while Claude saves.
          </div>
          <Show when={claude()?.warning}>
            <div class="text-sm mb-2" style={{ color: 'var(--danger, #c0392b)' }}>{claude()?.warning}</div>
          </Show>
          <div class="flex items-center gap-2 text-sm mb-2">
            <button class="btn btn-sm btn-primary" onClick={addToClaude} disabled={!!claude()?.warning}>
              {claude()?.added ? 'Connect again' : 'Add Jotly to Claude Desktop'}
            </button>
            <span class="text-fg-muted">
              {claude()?.added
                ? 'Connected. If Claude doesn\'t show Jotly yet, quit and reopen Claude Desktop.'
                : claude()?.claude_found
                  ? 'Then quit and reopen Claude Desktop.'
                  : "Claude Desktop wasn't found on this computer. You can still add Jotly now and install Claude later."}
            </span>
          </div>
          <Show when={claude()?.added}>
            <div class="text-caption text-fg-muted mb-2">
              {claude()?.last_used
                ? `Last used by Claude: ${claude()?.last_used}`
                : 'Claude hasn\'t started Jotly yet. Quit Claude Desktop completely (from the menu bar or the tray icon near the clock) and open it again.'}
            </div>
          </Show>
          <button class="btn btn-sm btn-ghost" onClick={() => setShowSnippet(!showSnippet())}>
            {showSnippet() ? 'Hide manual setup' : 'Manual setup'}
          </button>
          <Show when={claude()?.claude_log}>
            <button class="btn btn-sm btn-ghost" onClick={() => setShowClaudeLog(!showClaudeLog())}>
              {showClaudeLog() ? 'Hide Claude\'s log' : 'Claude\'s log for Jotly'}
            </button>
          </Show>
          <Show when={showClaudeLog() && claude()?.claude_log}>
            <pre class="text-caption mt-2" style={{ 'white-space': 'pre-wrap', 'word-break': 'break-all' }}>{claude()?.claude_log}</pre>
            <button class="btn btn-sm btn-ghost" onClick={() => copyText(claude()?.claude_log ?? '', 'Log')}>Copy</button>
          </Show>
          <Show when={showSnippet()}>
            <div class="text-caption text-fg-muted mt-2 mb-1">
              Quit Claude Desktop, then add this to Claude's settings file{(claude()?.config_paths.length ?? 0) > 1 ? 's' : ''}{claude()?.config_paths.length ? `: ${claude()?.config_paths.join(' and ')}` : ''}. In newer Claude Desktop versions, Settings → Desktop app → Extensions → Edit config opens the file Claude reads, and jotly then shows under Local MCP servers.
            </div>
            <pre class="text-caption" style={{ 'white-space': 'pre-wrap', 'word-break': 'break-all' }}>{claude()?.snippet}</pre>
            <button class="btn btn-sm btn-ghost" onClick={() => copyText(claude()?.snippet ?? '', 'Settings')}>Copy</button>
          </Show>
        </Show>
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
