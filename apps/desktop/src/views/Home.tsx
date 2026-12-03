import { createSignal, For, onMount, Show } from 'solid-js';
import { useApp, type Grant } from '../stores/app';

export function Home({ app }: { app: ReturnType<typeof useApp> }) {
  const [shared, setShared] = createSignal<Grant[]>([]);

  onMount(async () => {
    // `You` is the local user id used by the single-user build.
    try { setShared(await app.sharedWithMe('00000000-0000-0000-0000-000000000001')); } catch { /* ignore */ }
  });

  return (
    <main class="flex flex-col h-full p-6 overflow-y-auto">
      <header class="mb-6">
        <h1 class="text-h1 font-700 mb-1">Home</h1>
        <div class="text-sm text-fg-muted">Your dashboard</div>
      </header>
      <div class="grid grid-cols-2 gap-4">
        <section class="card">
          <div class="font-medium text-sm mb-3">Pinned</div>
          <Show when={app.notes().filter((n) => n.pinned).length > 0} fallback={<div class="text-sm text-fg-muted">Nothing pinned.</div>}>
            <ul class="list-none text-sm">
              <For each={app.notes().filter((n) => n.pinned).slice(0, 5)}>
                {(n) => <li class="p-1 cursor-pointer hover:bg-surface-2" onClick={() => { app.setView('notes'); app.setSelectedNoteId(n.id); }}>{n.title || 'Untitled'}</li>}
              </For>
            </ul>
          </Show>
        </section>
        <section class="card">
          <div class="font-medium text-sm mb-3">Recent notes</div>
          <ul class="list-none text-sm">
            <For each={app.notes().slice(0, 5)}>
              {(n) => <li class="p-1 cursor-pointer hover:bg-surface-2" onClick={() => { app.setView('notes'); app.setSelectedNoteId(n.id); }}>{n.title || 'Untitled'}</li>}
            </For>
            <Show when={app.notes().length === 0}>
              <li class="text-fg-muted">No notes yet.</li>
            </Show>
          </ul>
        </section>
        <section class="card">
          <div class="font-medium text-sm mb-3">Shared with me</div>
          <Show when={shared().length > 0} fallback={<div class="text-sm text-fg-muted">Nothing shared with you yet.</div>}>
            <ul class="list-none text-sm">
              <For each={shared()}>
                {(g) => (
                  <li class="p-1 flex items-center justify-between">
                    <span class="cursor-pointer hover:underline" onClick={() => { app.setView('notes'); app.setSelectedNoteId(g.target_id); }}>
                      {g.target_type} {g.target_id.slice(0, 8)}…
                    </span>
                    <span class="badge">{g.role}</span>
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </section>
        <section class="card">
          <div class="font-medium text-sm mb-3">Scratch pad</div>
          <textarea class="input w-full h-32" placeholder="Jot something down…" />
        </section>
      </div>
    </main>
  );
}
