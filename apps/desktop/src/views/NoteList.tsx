import { createMemo, onMount, For, Show } from 'solid-js';
import { useApp } from '../stores/app';

export function NoteList({ app }: { app: ReturnType<typeof useApp> }) {
  const notes = createMemo(() => app.notes());
  const loading = app.loading();

  onMount(() => {
    app.loadNotes();
  });

  return (
    <div class="flex flex-col h-full">
      <div class="p-3 border-b border-border flex items-center justify-between">
        <input class="input w-full max-w-xs" placeholder="Search notes…" />
        <button class="btn btn-sm btn-primary" onClick={() => {
          const title = prompt('Note title');
          if (title) app.createNote(title, '');
        }}>
          New note
        </button>
      </div>
      {loading ? (
        <div class="p-6 text-center text-fg-muted">Loading…</div>
      ) : (
        <ul class="flex-1 overflow-y-auto list-none divide-y divide-border">
          <For each={notes()}>
            {(note) => (
              <li class="p-3 cursor-pointer hover:bg-surface-2 border-b border-border/50"
                   onClick={() => app.setSelectedNoteId(note.id)}>
                <div class="font-medium text-sm">{note.title || 'Untitled'}</div>
                <div class="text-caption text-fg-muted">{new Date(note.updated).toLocaleDateString()}</div>
              </li>
            )}
          </For>
          <Show when={notes().length === 0}>
            <div class="p-6 text-center text-fg-muted">No notes yet.</div>
          </Show>
        </ul>
      )}
    </div>
  );
}
