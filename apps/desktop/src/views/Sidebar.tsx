import { For, Show, createMemo, createSignal } from 'solid-js';
import type { App, View } from '../stores/app';
import { isTauri } from '../lib/api';
import {
  IconBook, IconChevron, IconCloud, IconEdit, IconHome, IconMoon, IconNote, IconPlus, IconSearch, IconSettings,
  IconStar, IconSun, IconTag, IconTasks, IconTrash, IconX,
} from '../components/Icons';

export function Sidebar(props: { app: App }) {
  const app = props.app;
  const [tagFilter, setTagFilter] = createSignal('');
  const [nbOpen, setNbOpen] = createSignal(true);
  const [tagOpen, setTagOpen] = createSignal(true);
  const [ssOpen, setSsOpen] = createSignal(true);

  const f = () => app.filter();
  const inNotes = () => app.view() === 'notes';
  const navActive = (v: View) => app.view() === v;
  const pinnedCount = createMemo(() => app.notes().filter((n) => n.pinned).length);
  const shownTags = createMemo(() => {
    const q = tagFilter().trim().toLowerCase();
    return app.tags().filter((t) => !q || t.name.toLowerCase().includes(q));
  });

  async function newNotebook() {
    const name = await app.promptText('New notebook', { placeholder: 'Notebook name', message: 'Saved in your Jotly library on this computer, and copied to your backup folder (for example OneDrive) when cloud backup is on.', confirmLabel: 'Create' });
    if (!name) return;
    const nb = await app.createNotebook(name);
    app.openFilter({ kind: 'notebook', id: nb.id });
  }
  async function newTag() {
    const name = await app.promptText('New tag', { placeholder: 'Tag name', confirmLabel: 'Create' });
    if (name) await app.createTag(name.replace(/^#/, ''));
  }

  return (
    <aside class="sidebar" aria-label="Navigation">
      <div class="flex items-center" style={{ gap: '10px', padding: '14px 16px 10px' }}>
        <img src="/jotly-logo.png" alt="" width="28" height="28" style={{ 'border-radius': '7px', cursor: 'pointer' }} title="About Jotly" onClick={() => app.openAbout()} />
        <span style={{ 'font-weight': 700, 'font-size': '17px', 'letter-spacing': '-0.01em', flex: '1' }}>Jotly</span>
        <button
          class="icon-btn"
          title={app.theme() === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
          aria-label="Toggle theme"
          onClick={() => app.setTheme(app.theme() === 'dark' ? 'light' : 'dark')}
        >
          <Show when={app.theme() === 'dark'} fallback={<IconMoon />}>
            <IconSun />
          </Show>
        </button>
      </div>
      <div class="new-note-row" style={{ padding: '0 12px 8px' }}>
        <button class="btn btn-primary new-note-btn" onClick={() => app.createNote('', '')}>
          <IconPlus /> New note
        </button>
        <button class="btn btn-primary new-note-tpl" title="New from template (Ctrl+Shift+N)" aria-label="New note from template" onClick={() => app.openTemplatePicker()}>
          <IconNote size={16} />
        </button>
      </div>

      <nav class="sidebar-scroll">
        <button class="nav-item" classList={{ active: navActive('home') }} onClick={() => app.setView('home')}>
          <IconHome /> <span class="label">Home</span>
        </button>
        <button class="nav-item" classList={{ active: inNotes() && f().kind === 'all' }} onClick={() => app.openFilter({ kind: 'all' })}>
          <IconNote /> <span class="label">Notes</span> <span class="count">{app.notes().length}</span>
        </button>
        <button class="nav-item" classList={{ active: inNotes() && f().kind === 'pinned' }} onClick={() => app.openFilter({ kind: 'pinned' })}>
          <IconStar /> <span class="label">Shortcuts</span> <span class="count">{pinnedCount()}</span>
        </button>
        <button class="nav-item" classList={{ active: navActive('tasks') }} onClick={() => app.setView('tasks')}>
          <IconTasks /> <span class="label">Tasks</span>
        </button>
        <button class="nav-item" classList={{ active: navActive('search') }} onClick={() => app.setView('search')}>
          <IconSearch /> <span class="label">Search</span> <kbd style={{ 'font-size': '10px' }}>Ctrl K</kbd>
        </button>

        {/* Notebooks */}
        <div class="nav-section">
          <div class="nav-heading">
            <button style={{ gap: '4px', 'font-weight': 700 }} aria-expanded={nbOpen()} onClick={() => setNbOpen(!nbOpen())}>
              <span style={{ transform: nbOpen() ? 'none' : 'rotate(-90deg)', display: 'inline-flex' }}><IconChevron size={12} /></span>
              NOTEBOOKS
            </button>
            <Show when={isTauri()}>
              <button title="Open a notebook shared from another computer" aria-label="Open shared notebook" onClick={() => app.setSharedDialog({ mode: 'open' })}>
                <IconCloud size={14} />
              </button>
            </Show>
            <button title="New notebook" aria-label="New notebook" onClick={newNotebook}>
              <IconPlus size={14} />
            </button>
          </div>
          <Show when={nbOpen()}>
            <For each={app.notebooks()} fallback={<div class="text-caption text-fg-muted" style={{ padding: '4px 8px' }}>No notebooks yet.</div>}>
              {(nb) => (
                <div
                  class="nav-item"
                  classList={{ active: inNotes() && f().kind === 'notebook' && (f() as { id: string }).id === nb.id }}
                  role="button"
                  tabindex="0"
                  onClick={() => app.openFilter({ kind: 'notebook', id: nb.id })}
                  onKeyDown={(e) => e.key === 'Enter' && app.openFilter({ kind: 'notebook', id: nb.id })}
                >
                  <Show when={app.sharedInfo(nb.id)} fallback={<IconBook />}>
                    {(sh) => (
                      <span class="nb-shared" classList={{ 'sync-error': !!sh().last_error }} title={sh().last_error ? `Sync problem: ${sh().last_error}` : `Shared between computers through ${sh().folder}`}>
                        <IconCloud />
                      </span>
                    )}
                  </Show>
                  <span class="label">{nb.name}</span>
                  <span class="count">{app.countForNotebook(nb.id)}</span>
                  <span class="row-actions">
                    <Show when={isTauri()}>
                      <button
                        class="icon-btn"
                        style={{ width: '22px', height: '22px' }}
                        title={app.sharedInfo(nb.id) ? 'Shared notebook: status' : 'Share between computers (OneDrive, iCloud, Google Drive, Dropbox)'}
                        aria-label={`Share ${nb.name} between computers`}
                        onClick={(e) => {
                          e.stopPropagation();
                          app.setSharedDialog({ mode: 'share', notebookId: nb.id });
                        }}
                      >
                        <IconCloud size={13} />
                      </button>
                    </Show>
                    <button
                      class="icon-btn"
                      style={{ width: '22px', height: '22px' }}
                      title="Rename notebook"
                      aria-label={`Rename ${nb.name}`}
                      onClick={async (e) => {
                        e.stopPropagation();
                        const name = await app.promptText('Rename notebook', { value: nb.name, confirmLabel: 'Rename' });
                        if (name && name !== nb.name) await app.renameNotebook(nb.id, name);
                      }}
                    >
                      <IconEdit size={13} />
                    </button>
                    <button
                      class="icon-btn"
                      style={{ width: '22px', height: '22px' }}
                      title="Delete notebook"
                      aria-label={`Delete ${nb.name}`}
                      onClick={async (e) => {
                        e.stopPropagation();
                        const c = app.countForNotebook(nb.id);
                        const ok = await app.confirmAction(`Delete "${nb.name}"?`, {
                          message:
                            (c ? `Its ${c} note${c === 1 ? '' : 's'} will be moved to the trash.` : 'This notebook is empty.') +
                            (app.sharedInfo(nb.id) ? ' It stops syncing on this computer only: your other computers keep the shared notebook.' : ''),
                          confirmLabel: 'Delete notebook',
                          danger: true,
                        });
                        if (ok) await app.deleteNotebook(nb.id);
                      }}
                    >
                      <IconTrash size={13} />
                    </button>
                  </span>
                </div>
              )}
            </For>
          </Show>
        </div>

        {/* Tags */}
        <div class="nav-section">
          <div class="nav-heading">
            <button style={{ gap: '4px', 'font-weight': 700 }} aria-expanded={tagOpen()} onClick={() => setTagOpen(!tagOpen())}>
              <span style={{ transform: tagOpen() ? 'none' : 'rotate(-90deg)', display: 'inline-flex' }}><IconChevron size={12} /></span>
              TAGS
            </button>
            <button title="New tag" aria-label="New tag" onClick={newTag}>
              <IconPlus size={14} />
            </button>
          </div>
          <Show when={tagOpen()}>
            <Show when={app.tags().length > 6}>
              <input
                class="input input-sm"
                style={{ height: '26px', margin: '2px 0 4px' }}
                placeholder="Filter tags"
                aria-label="Filter tags"
                value={tagFilter()}
                onInput={(e) => setTagFilter(e.currentTarget.value)}
              />
            </Show>
            <For each={shownTags()} fallback={<div class="text-caption text-fg-muted" style={{ padding: '4px 8px' }}>No tags yet.</div>}>
              {(t) => (
                <div
                  class="nav-item"
                  classList={{ active: inNotes() && f().kind === 'tag' && (f() as { id: string }).id === t.id }}
                  role="button"
                  tabindex="0"
                  onClick={() => app.openFilter({ kind: 'tag', id: t.id })}
                  onKeyDown={(e) => e.key === 'Enter' && app.openFilter({ kind: 'tag', id: t.id })}
                >
                  <IconTag /> <span class="label">{t.name}</span>
                  <span class="count">{app.countForTag(t.id)}</span>
                  <span class="row-actions">
                    <button
                      class="icon-btn"
                      style={{ width: '22px', height: '22px' }}
                      title="Rename tag"
                      aria-label={`Rename tag ${t.name}`}
                      onClick={async (e) => {
                        e.stopPropagation();
                        const name = await app.promptText('Rename tag', { value: t.name, confirmLabel: 'Rename' });
                        if (name && name !== t.name) await app.renameTag(t.id, name.replace(/^#/, ''));
                      }}
                    >
                      <IconEdit size={13} />
                    </button>
                    <button
                      class="icon-btn"
                      style={{ width: '22px', height: '22px' }}
                      title="Delete tag"
                      aria-label={`Delete tag ${t.name}`}
                      onClick={async (e) => {
                        e.stopPropagation();
                        const ok = await app.confirmAction(`Delete tag "${t.name}"?`, {
                          message: 'The tag is removed from all notes. The notes themselves are kept.',
                          confirmLabel: 'Delete tag',
                          danger: true,
                        });
                        if (ok) await app.deleteTag(t.id);
                      }}
                    >
                      <IconTrash size={13} />
                    </button>
                  </span>
                </div>
              )}
            </For>
          </Show>
        </div>

        {/* Saved searches */}
        <Show when={app.savedSearches().length > 0}>
          <div class="nav-section">
            <div class="nav-heading">
              <button style={{ gap: '4px', 'font-weight': 700 }} aria-expanded={ssOpen()} onClick={() => setSsOpen(!ssOpen())}>
                <span style={{ transform: ssOpen() ? 'none' : 'rotate(-90deg)', display: 'inline-flex' }}><IconChevron size={12} /></span>
                SAVED SEARCHES
              </button>
            </div>
            <Show when={ssOpen()}>
              <For each={app.savedSearches()}>
                {(s) => (
                  <div
                    class="nav-item"
                    classList={{ active: inNotes() && f().kind === 'search' && (f() as { query: string }).query === s.query }}
                    role="button"
                    tabindex="0"
                    title={s.query}
                    onClick={() => app.runSearch(s.query)}
                    onKeyDown={(e) => e.key === 'Enter' && app.runSearch(s.query)}
                  >
                    <IconSearch /> <span class="label">{s.name}</span>
                    <span class="row-actions">
                      <button
                        class="icon-btn"
                        style={{ width: '22px', height: '22px' }}
                        title="Delete saved search"
                        aria-label={`Delete saved search ${s.name}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          app.deleteSavedSearch(s.id);
                        }}
                      >
                        <IconX size={13} />
                      </button>
                    </span>
                  </div>
                )}
              </For>
            </Show>
          </div>
        </Show>

        <div class="nav-section">
          <button class="nav-item" classList={{ active: navActive('trash') }} onClick={() => app.setView('trash')}>
            <IconTrash /> <span class="label">Trash</span>
          </button>
          <button class="nav-item" classList={{ active: navActive('settings') }} onClick={() => app.setView('settings')}>
            <IconSettings /> <span class="label">Settings</span>
          </button>
        </div>
      </nav>
      <Show when={!isTauri()}>
        <div class="mock-banner">Demo mode: data is stored in this browser only.</div>
      </Show>
    </aside>
  );
}
