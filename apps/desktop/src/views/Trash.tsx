import { createMemo, onMount, For, Show } from 'solid-js';
import { useApp } from '../stores/app';

export function Trash({ app }: { app: ReturnType<typeof useApp> }) {
  const notes = createMemo(() => app.notes());

  onMount(() => {
    app.loadNotes();
  });

  return (
    <main class="flex flex-col h-full p-6">
      <header class="mb-6">
        <h1 class="text-h1 font-700 mb-1">Trash</h1>
        <div class="text-sm text-fg-muted">Soft-deleted notes. Restore or permanently delete.</div>
      </header>
      <div class="flex-1 overflow-y-auto list-none divide-y divide-border">
        <For each={notes()}>
          {(note) => (
            <div class="p-3 border-b border-border/50 flex flex-col gap-2">
              <div class="font-medium text-sm">{note.title || 'Untitled'}</div>
              <div class="text-caption text-fg-muted">
                Deleted {new Date(note.deleted_at || note.updated).toLocaleDateString()}
              </div>
              <div class="flex gap-2">
                <button class="btn btn-sm btn-primary" onClick={() => app.restoreNote(note.id)}>
                  Restore
                </button>
                <button class="btn btn-sm btn-destructive" onClick={() => {
                  if (confirm('Permanently delete this note?')) {
                    // hard delete - would need a command
                  }
                }}>
                  Delete forever
                </button>
              </div>
            </div>
          )}
        </For>
        <Show when={notes().length === 0}>
          <div class="p-6 text-center text-fg-muted">Trash is empty.</div>
        </Show>
      </div>
    </main>
  );
}
