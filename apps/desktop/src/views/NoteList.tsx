import { For, Show, createMemo } from 'solid-js';
import type { App, SortKey } from '../stores/app';
import { relativeTime, snippet } from '../lib/html';
import { IconLock, IconPlus, IconSearch, IconStar, IconX } from '../components/Icons';

export function NoteList(props: { app: App }) {
  const app = props.app;
  const notes = app.visibleNotes;
  const tagName = (id: string) => app.tags().find((t) => t.id === id)?.name;
  const nbName = (id?: string) => (id ? app.notebooks().find((n) => n.id === id)?.name : undefined);
  const isSearch = createMemo(() => app.filter().kind === 'search');

  function onKeyDown(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    const list = notes();
    if (!list.length) return;
    e.preventDefault();
    const i = list.findIndex((n) => n.id === app.selectedNoteId());
    const next = e.key === 'ArrowDown' ? Math.min(i + 1, list.length - 1) : Math.max(i - 1, 0);
    app.setSelectedNoteId(list[next].id);
    (document.querySelector(`[data-note-id="${list[next].id}"]`) as HTMLElement | null)?.focus();
  }

  return (
    <section class="flex flex-col h-full" aria-label="Notes">
      <div class="note-list-header">
        <div class="flex items-center justify-between" style={{ 'margin-bottom': '10px', gap: '8px' }}>
          <div style={{ 'min-width': '0' }}>
            <h2 style={{ 'font-size': 'var(--fs-h3)', 'font-weight': 700, overflow: 'hidden', 'text-overflow': 'ellipsis', 'white-space': 'nowrap' }}>
              {app.filterTitle()}
            </h2>
            <div class="text-caption text-fg-muted">
              {notes().length} note{notes().length === 1 ? '' : 's'}
            </div>
          </div>
          <div class="flex items-center" style={{ gap: '4px' }}>
            <Show when={app.filter().kind !== 'all'}>
              <button class="icon-btn" title="Show all notes" aria-label="Clear filter" onClick={() => app.openFilter({ kind: 'all' })}>
                <IconX />
              </button>
            </Show>
            <button class="icon-btn" title="New note" aria-label="New note" onClick={() => app.createNote('', '')}>
              <IconPlus />
            </button>
          </div>
        </div>
        <div class="flex items-center" style={{ gap: '6px' }}>
          <div style={{ position: 'relative', flex: '1' }}>
            <span style={{ position: 'absolute', left: '8px', top: '7px', color: 'var(--fg-muted)' }}>
              <IconSearch size={15} />
            </span>
            <input
              class="input input-sm"
              style={{ 'padding-left': '28px' }}
              placeholder={isSearch() ? 'Refine results' : 'Find in notes'}
              aria-label="Filter notes"
              value={app.listQuery()}
              onInput={(e) => app.setListQuery(e.currentTarget.value)}
              onKeyDown={(e) => e.key === 'Escape' && app.setListQuery('')}
            />
          </div>
          <select class="select" aria-label="Sort notes" value={app.sort()} onChange={(e) => app.setSort(e.currentTarget.value as SortKey)}>
            <option value="updated">Updated</option>
            <option value="created">Created</option>
            <option value="title">Title</option>
          </select>
        </div>
      </div>
      <div class="note-list-scroll" role="listbox" aria-label="Notes" onKeyDown={onKeyDown}>
        <Show when={!app.loading() || notes().length > 0} fallback={<div class="p-3 text-sm text-fg-muted">Loading…</div>}>
          <For
            each={notes()}
            fallback={
              <div class="empty-state" style={{ 'padding-top': '48px' }}>
                <div>{app.listQuery() || isSearch() ? 'No matching notes.' : 'No notes here yet.'}</div>
                <Show when={!isSearch()}>
                  <button class="btn btn-primary btn-sm" onClick={() => app.createNote('', '')}>
                    New note
                  </button>
                </Show>
              </div>
            }
          >
            {(n) => (
              <button
                class="note-card"
                classList={{ active: app.selectedNoteId() === n.id }}
                data-note-id={n.id}
                role="option"
                aria-selected={app.selectedNoteId() === n.id}
                onClick={() => app.setSelectedNoteId(n.id)}
              >
                <div class="flex items-center" style={{ gap: '6px' }}>
                  <Show when={n.pinned}>
                    <span style={{ color: 'var(--accent-text)', display: 'inline-flex' }} title="Shortcut">
                      <IconStar size={13} />
                    </span>
                  </Show>
                  <Show when={n.encrypted}>
                    <span style={{ color: 'var(--fg-muted)', display: 'inline-flex' }} title="Encrypted">
                      <IconLock size={13} />
                    </span>
                  </Show>
                  <div class="title" style={{ flex: '1' }}>{n.title || 'Untitled'}</div>
                </div>
                <div class="snippet">{n.encrypted ? 'Encrypted note' : snippet(n.body_text) || 'No additional text'}</div>
                <div class="meta">
                  <span>{relativeTime(n.updated)}</span>
                  <Show when={app.filter().kind !== 'notebook' && nbName(n.notebook_id)}>
                    <span>· {nbName(n.notebook_id)}</span>
                  </Show>
                  <For each={app.noteTagIds(n.id).slice(0, 3)}>
                    {(tid) => <Show when={tagName(tid)}><span class="chip" style={{ height: '18px' }}>{tagName(tid)}</span></Show>}
                  </For>
                  <Show when={app.noteTagIds(n.id).length > 3}>
                    <span>+{app.noteTagIds(n.id).length - 3}</span>
                  </Show>
                </div>
              </button>
            )}
          </For>
        </Show>
      </div>
    </section>
  );
}
