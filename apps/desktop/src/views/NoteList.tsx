import { For, Show, createEffect, createMemo, createSignal, on, onCleanup, onMount } from 'solid-js';
import type { App, SortKey } from '../stores/app';
import { relativeTime, snippet } from '../lib/html';
import { IconCopy, IconBook, IconLock, IconPlus, IconSearch, IconStar, IconTag, IconTrash, IconX } from '../components/Icons';

export function NoteList(props: { app: App }) {
  const app = props.app;
  const notes = app.visibleNotes;
  const tagName = (id: string) => app.tags().find((t) => t.id === id)?.name;
  const nbName = (id?: string) => (id ? app.notebooks().find((n) => n.id === id)?.name : undefined);
  const isSearch = createMemo(() => app.filter().kind === 'search');

  // Multi-select: Ctrl/Cmd-click toggles, Shift-click picks a range.
  const [picked, setPicked] = createSignal<Set<string>>(new Set());
  let anchor: string | null = null;
  const multi = () => picked().size >= 2;
  const isPicked = (id: string) => multi() && picked().has(id);
  const clearPicked = () => { setPicked(new Set<string>()); setBulkMenu(null); };
  // Different list (notebook/tag/search) → start fresh.
  createEffect(on(() => [app.filter(), app.listQuery()], () => clearPicked(), { defer: true }));
  // Drop ids that left the list (deleted, moved out of the filter, ...).
  createEffect(() => {
    const visible = new Set(notes().map((n) => n.id));
    const cur = picked();
    if ([...cur].some((id) => !visible.has(id))) setPicked(new Set([...cur].filter((id) => visible.has(id))));
  });
  function clickNote(e: MouseEvent, id: string) {
    const list = notes();
    if (e.shiftKey) {
      const from = list.findIndex((n) => n.id === (anchor ?? app.selectedNoteId()));
      const to = list.findIndex((n) => n.id === id);
      if (from >= 0 && to >= 0) {
        const [a, b] = from < to ? [from, to] : [to, from];
        const next = new Set(e.ctrlKey || e.metaKey ? picked() : []);
        for (const n of list.slice(a, b + 1)) next.add(n.id);
        setPicked(next);
      }
    } else if (e.ctrlKey || e.metaKey) {
      const next = new Set(picked());
      if (next.size === 0 && app.selectedNoteId()) next.add(app.selectedNoteId()!);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      setPicked(next);
      anchor = id;
      if (!next.has(id)) return; // un-picked: keep the editor where it is
    } else {
      clearPicked();
      anchor = id;
    }
    app.setSelectedNoteId(id);
  }
  /** Notes an action should apply to: the whole selection if `id` is in it. */
  const targets = (id?: string) => (multi() && (!id || picked().has(id)) ? [...picked()] : id ? [id] : []);

  // Bulk action bar menus.
  const [bulkMenu, setBulkMenu] = createSignal<'move' | 'tag' | null>(null);
  async function bulkMove(notebookId?: string) {
    const ids = targets();
    setBulkMenu(null);
    let ok = 0;
    for (const id of ids) {
      try { await app.moveNote(id, notebookId); ok++; } catch { /* toast shown */ }
    }
    app.toast(`Moved ${ok} note${ok === 1 ? '' : 's'} to ${notebookId ? nbName(notebookId) ?? 'notebook' : 'no notebook'}`, 'success');
  }
  async function bulkTag(tagId: string | null) {
    setBulkMenu(null);
    let id = tagId;
    if (!id) {
      const name = (await app.promptText('New tag', { placeholder: 'Tag name', confirmLabel: 'Add tag' }))?.trim().replace(/^#/, '');
      if (!name) return;
      id = (await app.createTag(name))?.id ?? null;
      if (!id) return;
    }
    const ids = targets();
    for (const nid of ids) {
      const cur = app.noteTagIds(nid);
      if (!cur.includes(id)) await app.setNoteTags(nid, [...cur, id]);
    }
    app.toast(`Tagged ${ids.length} note${ids.length === 1 ? '' : 's'} with ${tagName(id) ?? 'tag'}`, 'success');
  }
  async function bulkShortcut(ids: string[]) {
    const pin = ids.some((id) => !app.notes().find((n) => n.id === id)?.pinned);
    for (const id of ids) {
      const n = app.notes().find((x) => x.id === id);
      if (n && n.pinned !== pin) await app.setPinned(id, pin, true).catch(() => {});
    }
    app.toast(pin ? `Added ${ids.length} notes to Shortcuts` : `Removed ${ids.length} notes from Shortcuts`, 'success');
  }

  // Right-click menu on a note card.
  const [menu, setMenu] = createSignal<{ id: string; x: number; y: number } | null>(null);
  const closeMenu = () => setMenu(null);
  onMount(() => {
    const onDoc = (e: Event) => {
      if (e.target instanceof Element && e.target.closest('.note-ctx-menu')) return;
      closeMenu();
      if (!(e.target instanceof Element && e.target.closest('.bulk-bar'))) setBulkMenu(null);
    };
    const onEsc = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (menu() || bulkMenu()) { closeMenu(); setBulkMenu(null); }
      else if (multi() && (e.target as HTMLElement)?.closest?.('.note-list-scroll, .bulk-bar')) clearPicked();
    };
    document.addEventListener('mousedown', onDoc);
    document.addEventListener('keydown', onEsc);
    window.addEventListener('blur', onDoc);
    onCleanup(() => {
      document.removeEventListener('mousedown', onDoc);
      document.removeEventListener('keydown', onEsc);
      window.removeEventListener('blur', onDoc);
    });
  });
  function openMenu(e: MouseEvent, id: string) {
    e.preventDefault();
    if (!isPicked(id)) { clearPicked(); app.setSelectedNoteId(id); }
    // Keep the menu inside the window.
    setMenu({ id, x: Math.min(e.clientX, window.innerWidth - 210), y: Math.min(e.clientY, window.innerHeight - 170) });
  }
  async function trash(id: string) {
    closeMenu();
    const ids = targets(id);
    try {
      if (ids.length > 1) {
        clearPicked();
        await app.trashNotes(ids);
        return;
      }
      await app.deleteNote(id);
    } catch {
      /* toast already shown */
    }
  }

  function onKeyDown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a' && (e.target as HTMLElement).closest('[data-note-id]')) {
      e.preventDefault();
      setPicked(new Set(notes().map((n) => n.id)));
      return;
    }
    if ((e.key === 'Delete' || (e.key === 'Backspace' && (e.metaKey || e.ctrlKey))) && app.selectedNoteId()) {
      const target = e.target as HTMLElement;
      if (target.closest('[data-note-id]')) {
        e.preventDefault();
        void trash(app.selectedNoteId()!);
      }
      return;
    }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    const list = notes();
    if (!list.length) return;
    e.preventDefault();
    if (!e.shiftKey) clearPicked();
    const i = list.findIndex((n) => n.id === app.selectedNoteId());
    const next = e.key === 'ArrowDown' ? Math.min(i + 1, list.length - 1) : Math.max(i - 1, 0);
    if (e.shiftKey) {
      const next2 = new Set(picked());
      if (next2.size === 0 && app.selectedNoteId()) next2.add(app.selectedNoteId()!);
      next2.add(list[next].id);
      setPicked(next2);
    }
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
        <Show when={multi()} fallback={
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
        }>
        <div class="bulk-bar" role="toolbar" aria-label="Selected notes">
          <button class="bulk-btn bulk-clear" title="Clear selection (Esc)" aria-label="Clear selection" onClick={clearPicked}><IconX size={14} /></button>
          <span class="bulk-count">{picked().size} selected</span>
          <div style={{ position: 'relative' }}>
            <button class="bulk-btn" title="Move to notebook" aria-label="Move to notebook" aria-haspopup="menu" onClick={() => setBulkMenu(bulkMenu() === 'move' ? null : 'move')}>
              <IconBook size={14} /> <span class="lbl">Move</span>
            </button>
            <Show when={bulkMenu() === 'move'}>
              <div class="menu bulk-menu" role="menu">
                <For each={app.notebooks()}>
                  {(nb) => <button class="menu-item" role="menuitem" onClick={() => void bulkMove(nb.id)}>{nb.name}</button>}
                </For>
                <button class="menu-item" role="menuitem" onClick={() => void bulkMove(undefined)}>No notebook</button>
              </div>
            </Show>
          </div>
          <div style={{ position: 'relative' }}>
            <button class="bulk-btn" title="Add tag" aria-label="Add tag" aria-haspopup="menu" onClick={() => setBulkMenu(bulkMenu() === 'tag' ? null : 'tag')}>
              <IconTag size={14} /> <span class="lbl">Tag</span>
            </button>
            <Show when={bulkMenu() === 'tag'}>
              <div class="menu bulk-menu" role="menu">
                <For each={app.tags()}>
                  {(t) => <button class="menu-item" role="menuitem" onClick={() => void bulkTag(t.id)}>{t.name}</button>}
                </For>
                <button class="menu-item" role="menuitem" onClick={() => void bulkTag(null)}><IconPlus size={14} /> New tag…</button>
              </div>
            </Show>
          </div>
          <button class="bulk-btn" title="Add to / remove from Shortcuts" aria-label="Toggle Shortcuts" onClick={() => void bulkShortcut(targets())}>
            <IconStar size={14} /> <span class="lbl">Star</span>
          </button>
          <button class="bulk-btn" title="Move to trash (Delete)" aria-label="Move selected notes to trash" onClick={() => { const ids = targets(); clearPicked(); void app.trashNotes(ids); }}>
            <IconTrash size={14} /> <span class="lbl">Trash</span>
          </button>
        </div>
      </Show>
      </div>
      <div class="note-list-scroll" role="listbox" aria-label="Notes" aria-multiselectable="true" onKeyDown={onKeyDown}>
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
              <div class="note-row" onContextMenu={(e) => openMenu(e, n.id)}>
              <button
                class="note-card"
                classList={{ active: app.selectedNoteId() === n.id, picked: isPicked(n.id) }}
                data-note-id={n.id}
                role="option"
                aria-selected={app.selectedNoteId() === n.id || isPicked(n.id)}
                onMouseDown={(e) => { if (e.shiftKey || e.ctrlKey || e.metaKey) e.preventDefault(); }}
                onClick={(e) => clickNote(e, n.id)}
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
              <button
                class="icon-btn note-row-trash"
                title={isPicked(n.id) ? `Move ${picked().size} selected notes to trash` : 'Move to trash (Delete)'}
                aria-label={isPicked(n.id) ? `Move ${picked().size} selected notes to trash` : `Move ${n.title || 'Untitled'} to trash`}
                onClick={(e) => { e.stopPropagation(); void trash(n.id); }}
              >
                <IconTrash size={15} />
              </button>
              </div>
            )}
          </For>
        </Show>
      </div>
      <Show when={menu()}>
        {(m) => {
          const n = () => app.notes().find((x) => x.id === m().id);
          const many = () => targets(m().id).length > 1;
          return (
            <Show when={!many()} fallback={
              <div class="menu note-ctx-menu" role="menu" style={{ position: 'fixed', left: `${m().x}px`, top: `${m().y}px`, 'margin-top': '0' }}>
                <button class="menu-item" role="menuitem" onClick={() => { closeMenu(); setBulkMenu('tag'); }}>
                  <IconTag size={14} /> Add tag to {picked().size} notes…
                </button>
                <button class="menu-item" role="menuitem" onClick={() => { closeMenu(); setBulkMenu('move'); }}>
                  <IconBook size={14} /> Move {picked().size} notes to notebook…
                </button>
                <button class="menu-item" role="menuitem" onClick={() => { closeMenu(); void bulkShortcut(targets(m().id)); }}>
                  <IconStar size={14} /> Toggle Shortcuts for {picked().size} notes
                </button>
                <button class="menu-item danger" role="menuitem" onClick={() => void trash(m().id)}>
                  <IconTrash size={14} /> Move {picked().size} notes to trash
                </button>
              </div>
            }>
            <div class="menu note-ctx-menu" role="menu" style={{ position: 'fixed', left: `${m().x}px`, top: `${m().y}px`, 'margin-top': '0' }}>
              <button class="menu-item" role="menuitem" onClick={() => { closeMenu(); const x = n(); if (x) void app.setPinned(x.id, !x.pinned); }}>
                <IconStar size={14} /> {n()?.pinned ? 'Remove from Shortcuts' : 'Add to Shortcuts'}
              </button>
              <button class="menu-item" role="menuitem" onClick={() => { closeMenu(); void app.duplicateNote(m().id); }}>
                <IconCopy size={14} /> Duplicate
              </button>
              <button class="menu-item danger" role="menuitem" onClick={() => void trash(m().id)}>
                <IconTrash size={14} /> Move to trash
              </button>
            </div>
            </Show>
          );
        }}
      </Show>
    </section>
  );
}
