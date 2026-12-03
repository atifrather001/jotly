import { For, Show, onMount } from 'solid-js';
import type { App } from '../stores/app';
import { relativeTime, snippet } from '../lib/html';
import { IconRestore, IconTrash } from '../components/Icons';

export function Trash(props: { app: App }) {
  const app = props.app;
  onMount(() => app.loadTrash());

  const sorted = () =>
    app.trashed().slice().sort((a, b) => (b.deleted_at ?? b.updated).localeCompare(a.deleted_at ?? a.updated));

  return (
    <section class="view" aria-label="Trash">
      <div class="view-inner">
        <header class="flex items-center justify-between" style={{ 'margin-bottom': '20px', gap: '12px' }}>
          <div>
            <h1 class="text-h1">Trash</h1>
            <div class="text-sm text-fg-muted">Deleted notes stay here until you restore them or delete them forever.</div>
          </div>
          <button
            class="btn btn-destructive"
            disabled={app.trashed().length === 0}
            onClick={async () => {
              const n = app.trashed().length;
              const ok = await app.confirmAction('Empty trash?', {
                message: `${n} note${n === 1 ? '' : 's'} will be permanently deleted. This cannot be undone.`,
                confirmLabel: 'Empty trash',
                danger: true,
              });
              if (ok) await app.emptyTrash();
            }}
          >
            <IconTrash /> Empty trash
          </button>
        </header>
        <div class="flex flex-col" style={{ gap: '8px' }}>
          <For each={sorted()} fallback={<div class="empty-state" style={{ 'padding-top': '64px' }}><IconTrash size={32} /><div>Trash is empty.</div></div>}>
            {(note) => (
              <div class="card flex items-center" style={{ gap: '12px' }}>
                <div style={{ flex: '1', 'min-width': '0' }}>
                  <div style={{ 'font-weight': 600 }}>{note.title || 'Untitled'}</div>
                  <div class="text-sm text-fg-muted" style={{ overflow: 'hidden', 'text-overflow': 'ellipsis', 'white-space': 'nowrap' }}>
                    {note.encrypted ? 'Encrypted note' : snippet(note.body_text, 120) || 'No additional text'}
                  </div>
                  <div class="text-caption text-fg-muted">Deleted {relativeTime(note.deleted_at || note.updated)}</div>
                </div>
                <button class="btn btn-sm btn-ghost" onClick={() => app.restoreNote(note.id)}>
                  <IconRestore size={14} /> Restore
                </button>
                <button
                  class="btn btn-sm btn-destructive"
                  onClick={async () => {
                    const ok = await app.confirmAction('Delete forever?', {
                      message: `"${note.title || 'Untitled'}" will be permanently deleted. This cannot be undone.`,
                      confirmLabel: 'Delete forever',
                      danger: true,
                    });
                    if (ok) await app.purgeNote(note.id);
                  }}
                >
                  Delete forever
                </button>
              </div>
            )}
          </For>
        </div>
        <Show when={app.trashed().length > 0}>
          <div class="text-caption text-fg-muted" style={{ 'margin-top': '16px' }}>
            {app.trashed().length} note{app.trashed().length === 1 ? '' : 's'} in trash
          </div>
        </Show>
      </div>
    </section>
  );
}
