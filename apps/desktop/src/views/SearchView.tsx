import { createSignal, For, Show, onMount } from 'solid-js';
import { useApp } from '../stores/app';

interface Hit {
  id: string;
  title: string;
  score: number;
}

export function SearchView({ app }: { app: ReturnType<typeof useApp> }) {
  const [text, setText] = createSignal('');
  const [hits, setHits] = createSignal<Hit[]>([]);
  const [notebook, setNotebook] = createSignal<string | undefined>(undefined);
  const [searched, setSearched] = createSignal(false);
  const [saveName, setSaveName] = createSignal('');

  onMount(() => {
    app.loadSavedSearches();
  });

  async function runSearch(raw?: string) {
    const q = raw ?? text();
    if (!q.trim()) {
      setHits([]);
      setSearched(false);
      return;
    }
    const res = await app.searchWithFilters({
      text: q,
      notebook_id: notebook(),
    });
    setHits(res.hits);
    setSearched(true);
  }

  // Debounced live search.
  let timer: ReturnType<typeof setTimeout> | undefined;
  function onInput(v: string) {
    setText(v);
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => runSearch(v), 120);
  }

  async function saveCurrent() {
    const name = saveName().trim();
    if (!name) return;
    await app.createSavedSearch(name, text());
    setSaveName('');
  }

  return (
    <section class="view" aria-label="Search"><div class="view-inner">
      <header class="mb-4">
        <h1 class="text-h1 font-700 mb-1">Search</h1>
        <div class="text-sm text-fg-muted">
          Query syntax: <code>notebook:Work tag:x -tag:y intitle:foo updated:-7d has:pdf "phrase" -negation prefix*</code>
        </div>
      </header>

      <div class="flex gap-2 mb-3">
        <input
          class="input flex-1"
          placeholder="Search notes…"
          value={text()}
          onInput={(e) => onInput(e.currentTarget.value)}
          onKeyDown={(e) => { if (e.key === 'Enter') runSearch(); }}
          autofocus
        />
        <select
          class="input"
          style={{ 'max-width': '180px' }}
          onChange={(e) => {
            const v = e.currentTarget.value;
            setNotebook(v || undefined);
            runSearch();
          }}
        >
          <option value="">All notebooks</option>
          <For each={app.notebooks()}>
            {(nb) => <option value={nb.id}>{nb.name}</option>}
          </For>
        </select>
        <button class="btn btn-primary" onClick={() => runSearch()}>Search</button>
        <Show when={searched() && hits().length > 0}>
          <button class="btn btn-ghost" onClick={() => app.runSearch(text())}>Open in note list</button>
        </Show>
      </div>

      {/* Saved searches */}
      <div class="flex flex-wrap items-center gap-2 mb-4">
        <For each={app.savedSearches()}>
          {(s) => (
            <span class="badge badge-accent" style={{ cursor: 'pointer' }}>
              <span onClick={() => { setText(s.query); runSearch(s.query); }}>{s.name}</span>
              <span
                style={{ 'margin-left': '6px', cursor: 'pointer' }}
                onClick={() => app.deleteSavedSearch(s.id)}
                title="Delete saved search"
              >×</span>
            </span>
          )}
        </For>
        <Show when={text().trim() !== ''}>
          <input
            class="input"
            style={{ 'max-width': '160px', height: '24px', 'font-size': '12px' }}
            placeholder="Save as…"
            value={saveName()}
            onInput={(e) => setSaveName(e.currentTarget.value)}
            onKeyDown={(e) => { if (e.key === 'Enter') saveCurrent(); }}
          />
          <button class="btn btn-sm btn-ghost" onClick={saveCurrent}>Save</button>
        </Show>
      </div>

      <div class="flex-1 overflow-y-auto">
        <Show when={searched() && hits().length === 0}>
          <div class="p-6 text-center text-fg-muted">No results for “{text()}”.</div>
        </Show>
        <Show when={!searched()}>
          <div class="p-6 text-center text-fg-muted">Type to search your notes.</div>
        </Show>
        <ul class="list-none divide-y divide-border">
          <For each={hits()}>
            {(h) => (
              <li class="p-3 cursor-pointer hover-bg-surface-2" style={{ "border-bottom": "1px solid var(--border)" }}
                  onClick={() => app.openNote(h.id)}>
                <div class="font-medium text-sm">{h.title || 'Untitled'}</div>
                <div class="text-sm text-fg-muted" style={{ overflow: 'hidden', 'text-overflow': 'ellipsis', 'white-space': 'nowrap' }}>
                  {(app.notes().find((n) => n.id === h.id)?.body_text ?? '').replace(/\s+/g, ' ').slice(0, 160)}
                </div>
              </li>
            )}
          </For>
        </ul>
      </div>
    </div></section>
  );
}
