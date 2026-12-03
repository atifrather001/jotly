import { createSignal, onMount, Show, For } from 'solid-js';
import { useApp } from '../stores/app';

interface Hit {
  id: string;
  title: string;
  score: number;
}

export function CommandPalette({ app }: { app: ReturnType<typeof useApp> }) {
  const [open, setOpen] = createSignal(false);
  const [query, setQuery] = createSignal('');
  const [hits, setHits] = createSignal<Hit[]>([]);
  let timer: ReturnType<typeof setTimeout> | undefined;

  onMount(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === 'k') {
        e.preventDefault();
        setOpen((o) => !o);
      } else if (e.key === 'Escape') {
        setOpen(false);
      }
    };
    document.addEventListener('keydown', handler);
    return () => document.removeEventListener('keydown', handler);
  });

  function onChange(v: string) {
    setQuery(v);
    if (timer) clearTimeout(timer);
    if (!v.trim()) {
      setHits([]);
      return;
    }
    timer = setTimeout(async () => {
      const res = await app.searchWithFilters({ text: v });
      setHits(res.hits.slice(0, 12));
    }, 100);
  }

  function choose(id: string) {
    setOpen(false);
    app.setView('notes');
    app.setSelectedNoteId(id);
  }

  return (
    <Show when={open()}>
      <div class="modal-overlay" onClick={() => setOpen(false)}>
        <div class="glass-panel w-full max-w-lg p-6" style={{ margin: '20vh auto 0' }} onClick={(e) => e.stopPropagation()}>
          <input
            class="input mb-3"
            placeholder="Search notes, notebooks, tags, commands…"
            value={query()}
            onInput={(e) => onChange(e.currentTarget.value)}
            autofocus
          />
          <ul class="list-none divide-y divide-border">
            <For each={hits()}>
              {(h) => (
                <li class="p-2 cursor-pointer hover:bg-surface-2 text-sm" onClick={() => choose(h.id)}>
                  {h.title || 'Untitled'}
                </li>
              )}
            </For>
          </ul>
          <Show when={query().trim() && hits().length === 0}>
            <div class="text-sm text-fg-muted p-2">No matches.</div>
          </Show>
          <div class="text-caption text-fg-muted mt-3">⌘K / Ctrl+K to toggle · Esc to close</div>
        </div>
      </div>
    </Show>
  );
}
