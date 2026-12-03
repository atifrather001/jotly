import { For, onMount } from 'solid-js';
import { useApp } from '../stores/app';

export function Sidebar({ app }: { app: ReturnType<typeof useApp> }) {
  onMount(() => {
    app.loadNotebooks();
    app.loadTags();
  });

  const itemClass =
    'w-full text-left px-3 py-2 rounded-lg text-sm font-medium transition-colors';

  function active(view: string) {
    return app.view() === view;
  }

  return (
    <aside class="sidebar">
      <div class="p-3 flex items-center gap-2">
        <div style={{ width: '28px', height: '28px', 'border-radius': '6px', background: 'var(--gradient-primary)' }}></div>
        <span style={{ 'font-weight': 700, 'font-size': '18px', 'letter-spacing': '-0.01em' }}>Jotly</span>
      </div>
      <nav class="flex-1 overflow-y-auto p-2 space-y-1">
        <button
          class={itemClass}
          classList={{ 'bg-accent text-accent-fg': active('home'), 'text-fg-muted hover:bg-surface-2': !active('home') }}
          onClick={() => app.setView('home')}
        >
          Home
        </button>
        <button
          class={itemClass}
          classList={{ 'bg-accent text-accent-fg': active('notes'), 'text-fg-muted hover:bg-surface-2': !active('notes') }}
          onClick={() => {
            app.setView('notes');
            app.loadNotes();
          }}
        >
          Notes
        </button>
        <button
          class={itemClass}
          classList={{ 'bg-accent text-accent-fg': active('tasks'), 'text-fg-muted hover:bg-surface-2': !active('tasks') }}
          onClick={() => {
            app.setView('tasks');
            app.listTasks();
          }}
        >
          Tasks
        </button>
        <button
          class={itemClass}
          classList={{ 'bg-accent text-accent-fg': active('search'), 'text-fg-muted hover:bg-surface-2': !active('search') }}
          onClick={() => {
            app.setView('search');
            app.loadSavedSearches();
          }}
        >
          Search
        </button>
        <button
          class={itemClass}
          classList={{ 'bg-accent text-accent-fg': active('trash'), 'text-fg-muted hover:bg-surface-2': !active('trash') }}
          onClick={() => {
            app.setView('trash');
            app.loadNotes();
          }}
        >
          Trash
        </button>

        <h3 class="text-caption text-fg-muted px-3 py-1 font-medium uppercase tracking-wider">Notebooks</h3>
        <For each={app.notebooks()}>
          {(nb) => (
            <div
              class="px-3 py-1.5 rounded-lg text-sm cursor-pointer hover:bg-surface-2"
              onClick={() => {
                app.setView('notes');
                app.loadNotes();
              }}
            >
              {nb.name}
            </div>
          )}
        </For>
        <button
          class="w-full text-left px-3 py-2 rounded-lg text-sm text-accent hover:bg-surface-2"
          onClick={() => {
            const name = typeof window !== 'undefined' ? window.prompt('Notebook name') : null;
            if (name) app.createNotebook(name);
          }}
        >
          + New notebook
        </button>

        <h3 class="text-caption text-fg-muted px-3 py-1 font-medium uppercase tracking-wider mt-4">Tags</h3>
        <div class="px-2 space-y-1">
          <For each={app.tags()}>
            {(tag) => (
              <div
                class="px-3 py-1.5 rounded-lg text-sm cursor-pointer hover:bg-surface-2"
                onClick={() => {
                  app.setView('notes');
                  app.loadNotes();
                }}
              >
                {tag.name}
              </div>
            )}
          </For>
        </div>
      </nav>
      <footer class="p-2 border-t border-border">
        <button
          class={itemClass}
          classList={{ 'bg-accent text-accent-fg': active('settings'), 'text-fg-muted hover:bg-surface-2': !active('settings') }}
          onClick={() => app.setView('settings')}
        >
          Settings
        </button>
        <div class="flex items-center gap-2 text-xs text-fg-muted px-3 py-1">
          <span>Jotly by NexaSecureAI</span>
        </div>
      </footer>
    </aside>
  );
}
