import { createMemo, createSignal, For, onMount, Show } from 'solid-js';
import type { App, Grant, Task } from '../stores/app';
import { relativeTime, snippet, textToHtml } from '../lib/html';
import { IconPlus, IconStar } from '../components/Icons';

const SCRATCH_KEY = 'jotly.scratch';

export function Home(props: { app: App }) {
  const app = props.app;
  const [shared, setShared] = createSignal<Grant[]>([]);
  const [tasks, setTasks] = createSignal<Task[]>([]);
  const [scratch, setScratch] = createSignal(localStorage.getItem(SCRATCH_KEY) ?? '');

  onMount(async () => {
    // `You` is the local user id used by the single-user build.
    try {
      setShared(await app.sharedWithMe('00000000-0000-0000-0000-000000000001'));
    } catch {
      /* ignore */
    }
    try {
      setTasks((await app.listTasks()).filter((t) => !t.done));
    } catch {
      /* ignore */
    }
  });

  const recent = createMemo(() => app.notes().slice().sort((a, b) => b.updated.localeCompare(a.updated)).slice(0, 6));
  const pinned = createMemo(() => app.notes().filter((n) => n.pinned).slice(0, 6));
  const greeting = () => {
    const h = new Date().getHours();
    return h < 12 ? 'Good morning' : h < 18 ? 'Good afternoon' : 'Good evening';
  };

  async function scratchToNote() {
    const text = scratch().trim();
    if (!text) return;
    const first = text.split('\n')[0].slice(0, 80);
    await app.createNote(first, text, undefined, textToHtml(text));
    setScratch('');
    localStorage.removeItem(SCRATCH_KEY);
  }

  return (
    <section class="view" aria-label="Home">
      <div class="view-inner">
        <header class="flex items-center justify-between" style={{ 'margin-bottom': '24px' }}>
          <div>
            <h1 class="text-h1">{greeting()}</h1>
            <div class="text-sm text-fg-muted">{new Date().toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })}</div>
          </div>
          <button class="btn btn-primary" onClick={() => app.createNote('', '')}>
            <IconPlus /> New note
          </button>
        </header>

        <div class="section-title">Recent notes</div>
        <div class="grid" style={{ 'grid-template-columns': 'repeat(auto-fill, minmax(200px, 1fr))', gap: '10px', 'margin-bottom': '28px' }}>
          <For each={recent()} fallback={<div class="text-sm text-fg-muted">No notes yet. Create your first one.</div>}>
            {(n) => (
              <button class="home-card" onClick={() => app.openNote(n.id)}>
                <div style={{ 'font-weight': 600, overflow: 'hidden', 'text-overflow': 'ellipsis', 'white-space': 'nowrap' }}>{n.title || 'Untitled'}</div>
                <div class="text-sm text-fg-muted" style={{ height: '40px', overflow: 'hidden', margin: '4px 0' }}>{n.encrypted ? 'Encrypted note' : snippet(n.body_text, 90)}</div>
                <div class="text-caption text-fg-muted">{relativeTime(n.updated)}</div>
              </button>
            )}
          </For>
        </div>

        <div class="grid" style={{ 'grid-template-columns': 'repeat(auto-fit, minmax(280px, 1fr))', gap: '16px' }}>
          <div class="card">
            <div class="section-title flex items-center" style={{ gap: '6px' }}>
              <IconStar size={16} /> Shortcuts
            </div>
            <Show when={pinned().length > 0} fallback={<div class="text-sm text-fg-muted">Star a note to keep it here.</div>}>
              <For each={pinned()}>
                {(n) => (
                  <button class="nav-item" onClick={() => app.openNote(n.id)}>
                    <span class="label">{n.title || 'Untitled'}</span>
                  </button>
                )}
              </For>
            </Show>
          </div>

          <div class="card">
            <div class="section-title">Open tasks</div>
            <Show when={tasks().length > 0} fallback={<div class="text-sm text-fg-muted">No open tasks.</div>}>
              <For each={tasks().slice(0, 6)}>
                {(t) => (
                  <label class="flex items-center" style={{ gap: '8px', padding: '4px 0', cursor: 'pointer' }}>
                    <input
                      type="checkbox"
                      style={{ 'accent-color': 'var(--accent-2, #6E8137)' }}
                      onChange={async () => {
                        await app.toggleTask(t.id, true);
                        setTasks((l) => l.filter((x) => x.id !== t.id));
                      }}
                    />
                    <span class="text-sm" style={{ flex: '1' }}>{t.title}</span>
                    <Show when={t.due_at}>
                      <span class="text-caption text-fg-muted">{new Date(t.due_at!).toLocaleDateString()}</span>
                    </Show>
                  </label>
                )}
              </For>
              <button class="btn btn-sm btn-ghost" style={{ 'margin-top': '8px' }} onClick={() => app.setView('tasks')}>
                All tasks
              </button>
            </Show>
          </div>

          <div class="card">
            <div class="section-title">Scratch pad</div>
            <textarea
              class="scratch"
              placeholder="Jot something down. It is kept here until you turn it into a note."
              aria-label="Scratch pad"
              value={scratch()}
              onInput={(e) => {
                setScratch(e.currentTarget.value);
                localStorage.setItem(SCRATCH_KEY, e.currentTarget.value);
              }}
            />
            <button class="btn btn-sm btn-ghost" style={{ 'margin-top': '8px' }} disabled={!scratch().trim()} onClick={scratchToNote}>
              Save as note
            </button>
          </div>

          <Show when={shared().length > 0}>
            <div class="card">
              <div class="section-title">Shared with me</div>
              <For each={shared()}>
                {(g) => (
                  <div class="flex items-center justify-between" style={{ padding: '4px 0' }}>
                    <button class="text-sm" style={{ 'text-decoration': 'underline' }} onClick={() => app.openNote(g.target_id)}>
                      {app.notes().find((n) => n.id === g.target_id)?.title || `${g.target_type} ${g.target_id.slice(0, 8)}`}
                    </button>
                    <span class="badge">{g.role}</span>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </div>
      </div>
    </section>
  );
}
