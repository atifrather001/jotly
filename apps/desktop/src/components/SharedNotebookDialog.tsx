import { createMemo, createResource, createSignal, For, Show } from 'solid-js';
import type { App, SharedDiscovery, SharedNotebook } from '../stores/app';
import { errorMessage } from '../lib/api';
import { IconCloud, IconX } from './Icons';

/** "Last seen 5 s ago" style text. */
export function ago(iso: string | null | undefined): string {
  if (!iso) return 'never';
  const s = Math.max(0, Math.round((Date.now() - new Date(iso).getTime()) / 1000));
  if (s < 10) return 'just now';
  if (s < 60) return `${s} s ago`;
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  return new Date(iso).toLocaleString();
}

/** A computer counts as "open now" when it checked in during the last 3 minutes. */
export const isActive = (iso: string) => Date.now() - new Date(iso).getTime() < 3 * 60 * 1000;

/** Status of one shared notebook: folder, computers, last sync, problems. */
export function SharedStatus(props: { app: App; info: SharedNotebook; compact?: boolean }) {
  const app = props.app;
  const [busy, setBusy] = createSignal(false);
  async function syncNow() {
    setBusy(true);
    try {
      await app.syncNow();
      app.toast('Synced', 'success');
    } catch (e) {
      app.fail('Sync failed', e);
    } finally {
      setBusy(false);
    }
  }
  async function stop() {
    const ok = await app.confirmAction(`Stop syncing "${props.info.notebook_name}" on this computer?`, {
      message: 'The notebook and its notes stay on this computer, and the shared folder stays as it is for your other computers. You can open the folder again later.',
      confirmLabel: 'Stop syncing',
    });
    if (!ok) return;
    try {
      await app.stopSharing(props.info.notebook_id);
      app.toast('Stopped syncing on this computer', 'success');
    } catch (e) {
      app.fail('Could not stop syncing', e);
    }
  }
  return (
    <div class="flex flex-col gap-2">
      <div class="text-caption text-fg-muted" style={{ 'word-break': 'break-all' }}>
        Folder: <code>{props.info.folder}</code>
      </div>
      <div class="text-sm">
        <For each={props.info.devices}>
          {(d) => (
            <div class="flex items-center gap-2" style={{ padding: '2px 0' }}>
              <span class="sync-dot" classList={{ on: d.this_device || isActive(d.last_seen) }} />
              <span style={{ 'font-weight': d.this_device ? 600 : 400 }}>{d.name}</span>
              <span class="text-caption text-fg-muted">
                {d.platform}
                {d.this_device ? ' · this computer' : isActive(d.last_seen) ? ' · open now' : ` · last seen ${ago(d.last_seen)}`}
              </span>
            </div>
          )}
        </For>
      </div>
      <div class="text-caption text-fg-muted">
        {props.info.notes} note{props.info.notes === 1 ? '' : 's'} · last checked {ago(props.info.last_sync)}
      </div>
      <Show when={props.info.last_error}>
        <div class="text-caption" style={{ color: 'var(--danger, #c0392b)' }}>Problem: {props.info.last_error}</div>
      </Show>
      <div class="flex gap-2">
        <button class="btn btn-sm btn-ghost" disabled={busy()} onClick={syncNow}>Sync now</button>
        <button class="btn btn-sm btn-ghost" onClick={stop}>Stop syncing on this computer</button>
      </div>
    </div>
  );
}

/** Share a notebook through a cloud folder, or open one shared from another computer. */
export function SharedNotebookDialog(props: { app: App }) {
  const app = props.app;
  const close = () => app.setSharedDialog(null);
  const req = () => app.sharedDialog();
  const [path, setPath] = createSignal('');
  const [lookIn, setLookIn] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal('');
  const [folders] = createResource(() => !!req(), () => app.detectCloudFolders().catch(() => []));
  const [found, { refetch }] = createResource(
    () => (req()?.mode === 'open' ? { extra: lookIn() } : null),
    (k) => app.discoverSharedNotebooks(k.extra).catch((): SharedDiscovery => ({ found: [], searched: [] })),
  );
  const shareId = () => {
    const r = req();
    return r && r.mode === 'share' ? r.notebookId : null;
  };
  const notebook = createMemo(() => app.notebooks().find((n) => n.id === shareId()));
  const existing = createMemo(() => app.sharedInfo(shareId() ?? undefined));
  const list = () => found()?.found ?? [];
  const unreadable = () => (found()?.searched ?? []).filter((f) => f.error);
  // Notebooks on this computer that aren't shared yet (to start sharing from here).
  const unshared = createMemo(() => app.notebooks().filter((n) => !app.sharedInfo(n.id)));

  async function share(folder: string) {
    const id = shareId();
    if (!id || !folder.trim()) return;
    setBusy(true);
    setError('');
    try {
      const r = await app.shareNotebook(id, folder.trim());
      app.toast(`"${r.name}" is now shared in ${r.folder}`, 'success');
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  async function open(folder: string) {
    if (!folder.trim()) return;
    setBusy(true);
    setError('');
    try {
      const r = await app.openSharedNotebook(folder.trim());
      app.toast(`Opened shared notebook "${r.name}"`, 'success');
      close();
    } catch (e) {
      setError(errorMessage(e));
      // Show what is in that folder, e.g. several notebooks to pick from.
      if (folder !== lookIn()) setLookIn(folder);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Show when={req()}>
      <div class="dialog-overlay about-overlay" onMouseDown={(e) => e.target === e.currentTarget && close()} onKeyDown={(e) => e.key === 'Escape' && close()}>
        <div class="about" role="dialog" aria-modal="true" aria-label="Shared notebook" style={{ width: 'min(620px, 94vw)' }}>
          <div class="about-titlebar">
            <IconCloud size={16} />
            <span>{req()?.mode === 'open' ? 'Open a shared notebook' : `Share "${notebook()?.name ?? 'notebook'}" between computers`}</span>
            <button class="icon-btn" aria-label="Close" onClick={close}><IconX /></button>
          </div>
          <div style={{ padding: '16px 20px 20px', overflow: 'auto' }} class="flex flex-col gap-3">
            <Show when={req()?.mode === 'share'}>
              <Show
                when={existing()}
                fallback={
                  <>
                    <div class="text-sm">
                      Jotly keeps this notebook in a folder that OneDrive, iCloud Drive, Google Drive or Dropbox syncs. Open the same folder in Jotly on your
                      other computers and edits show up on all of them, usually within a few seconds of the cloud service copying the files.
                    </div>
                    <div class="text-caption text-fg-muted">
                      Jotly creates <code>Jotly/{notebook()?.name ?? 'Notebook'}</code> inside the folder you pick. Edits made at the same time on two computers are merged, and
                      nothing is overwritten.
                    </div>
                    <Show when={folders.loading}>
                      <div class="text-sm text-fg-muted">Looking for your cloud folders… If macOS asks whether Jotly may access them, choose Allow.</div>
                    </Show>
                    <Show when={(folders() ?? []).length > 0}>
                      <div class="flex flex-wrap gap-2">
                        <For each={folders()}>
                          {(f) => (
                            <button class="btn btn-sm btn-primary" disabled={busy()} title={f.path} onClick={() => share(f.path)}>
                              <IconCloud size={14} /> {f.name}
                            </button>
                          )}
                        </For>
                      </div>
                    </Show>
                    <div class="flex gap-2">
                      <input class="input flex-1" placeholder="Or another synced folder, e.g. C:\Users\you\Dropbox" value={path()} onInput={(e) => setPath(e.currentTarget.value)} />
                      <button class="btn btn-sm btn-ghost" disabled={busy() || !path().trim()} onClick={() => share(path())}>Share here</button>
                    </div>
                  </>
                }
              >
                {(info) => (
                  <>
                    <div class="text-sm">
                      This notebook is shared. To use it on another computer, open Jotly there and choose <strong>Open shared notebook…</strong> in the sidebar.
                    </div>
                    <SharedStatus app={app} info={info()} />
                  </>
                )}
              </Show>
            </Show>

            <Show when={req()?.mode === 'open'}>
              <Show when={!found.loading} fallback={<div class="text-sm text-fg-muted">Looking in your cloud folders… (up to 15 seconds)</div>}>
                <Show when={found()?.incomplete}>
                  <div class="text-sm">
                    Jotly stopped looking before it was done: the cloud service (on a Mac usually OneDrive or Google Drive) was still listing your folders. Wait a minute and
                    click <strong>Look again</strong>, or type the notebook's folder below, for example{' '}
                    <code>~/Library/CloudStorage/OneDrive-Personal/Jotly/&lt;notebook name&gt;</code>.
                  </div>
                </Show>
                <Show
                  when={list().length > 0}
                  fallback={
                    <Show when={!found()?.incomplete}>
                    <div class="card flex flex-col gap-2" style={{ padding: '12px 14px' }}>
                      <div class="text-sm" style={{ 'font-weight': 600 }}>No shared notebooks yet</div>
                      <div class="text-sm">
                        Sharing starts on the computer that has the notes: in Jotly there, point at the notebook in the sidebar and click its cloud icon, then pick your
                        cloud folder. Once the cloud service has copied the new <code>Jotly</code> folder to this computer, the notebook shows up here.
                      </div>
                      <Show when={unshared().length > 0}>
                        <div class="text-sm">Or share a notebook from this computer:</div>
                        <div class="flex flex-wrap gap-2">
                          <For each={unshared()}>
                            {(nb) => (
                              <button class="btn btn-sm btn-primary" onClick={() => app.setSharedDialog({ mode: 'share', notebookId: nb.id })}>
                                <IconCloud size={14} /> Share “{nb.name}”
                              </button>
                            )}
                          </For>
                        </div>
                      </Show>
                    </div>
                    </Show>
                  }
                >
                  <div class="text-sm">Shared notebooks found in this computer's cloud folders:</div>
                  <div class="flex flex-col gap-2">
                    <For each={list()}>
                      {(f) => (
                        <div class="card flex items-center gap-3" style={{ padding: '8px 12px' }}>
                          <IconCloud size={16} />
                          <div class="flex-1" style={{ 'min-width': 0 }}>
                            <div class="text-sm" style={{ 'font-weight': 600 }}>{f.name}</div>
                            <div class="text-caption text-fg-muted" style={{ overflow: 'hidden', 'text-overflow': 'ellipsis', 'white-space': 'nowrap' }} title={f.folder}>
                              {f.devices.length ? `Used on ${f.devices.join(', ')}` : f.folder}
                            </div>
                          </div>
                          <Show when={!f.linked} fallback={<span class="text-caption text-fg-muted">Already open</span>}>
                            <button class="btn btn-sm btn-primary" disabled={busy()} onClick={() => open(f.folder)}>Open</button>
                          </Show>
                        </div>
                      )}
                    </For>
                  </div>
                </Show>
                <Show when={(found()?.searched ?? []).length > 0}>
                  <div class="text-caption text-fg-muted">
                    Looked in: {(found()?.searched ?? []).map((f) => f.name).join(', ')}
                  </div>
                </Show>
                <For each={unreadable()}>
                  {(f) => <div class="text-caption" style={{ color: 'var(--danger, #c0392b)' }}>{f.name}: {f.error}</div>}
                </For>
              </Show>
              <div class="text-caption text-fg-muted">Or type or paste a folder: the notebook's folder, or the cloud folder that holds it.</div>
              <div class="flex gap-2">
                <input class="input flex-1" placeholder="e.g. ~/Library/CloudStorage/OneDrive-Personal" value={path()} onInput={(e) => setPath(e.currentTarget.value)} />
                <button class="btn btn-sm btn-ghost" disabled={busy() || !path().trim()} onClick={() => open(path())}>{busy() ? 'Opening…' : 'Open folder'}</button>
                <button class="btn btn-sm btn-ghost" onClick={() => { if (lookIn() === path()) void refetch(); else setLookIn(path()); }}>Look again</button>
              </div>
            </Show>

            <Show when={error()}>
              <div class="text-sm" style={{ color: 'var(--danger, #c0392b)' }}>{error()}</div>
            </Show>
            <div class="text-caption text-fg-muted">
              How fast changes arrive depends on the cloud service: usually a few seconds with OneDrive and Dropbox, sometimes longer with iCloud Drive and Google Drive.
              For best results, set the folder to stay downloaded on each computer (OneDrive: “Always keep on this device”).
            </div>
          </div>
        </div>
      </div>
    </Show>
  );
}
