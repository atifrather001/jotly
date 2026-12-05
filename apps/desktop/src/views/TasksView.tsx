import { createMemo, createSignal, For, onMount, Show } from 'solid-js';
import type { App, Task } from '../stores/app';
import { IconTrash } from '../components/Icons';

type Bucket = 'all' | 'today' | 'upcoming' | 'overdue' | 'nodate' | 'completed';

const LABELS: Record<Bucket, string> = {
  all: 'All open',
  today: 'Today',
  upcoming: 'Upcoming',
  overdue: 'Overdue',
  nodate: 'No date',
  completed: 'Completed',
};

/** Bucket by the user's local calendar day (the backend bucket query is UTC-only and skips undated tasks). */
function bucketOf(t: Task, now = new Date()): Exclude<Bucket, 'all'> {
  if (t.done) return 'completed';
  if (!t.due_at) return 'nodate';
  const due = new Date(t.due_at);
  const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const startTomorrow = new Date(startToday);
  startTomorrow.setDate(startToday.getDate() + 1);
  if (due < startToday) return 'overdue';
  if (due < startTomorrow) return due < now ? 'overdue' : 'today';
  return 'upcoming';
}

function fmtDue(iso: string) {
  const d = new Date(iso);
  const today = new Date();
  const sameDay = d.toDateString() === today.toDateString();
  const time = d.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' });
  return sameDay ? `Today ${time}` : `${d.toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' })} ${time}`;
}

export function TasksView(props: { app: App }) {
  const app = props.app;
  const [bucket, setBucket] = createSignal<Bucket>('all');
  const [tasks, setTasks] = createSignal<Task[]>([]);
  const [newTitle, setNewTitle] = createSignal('');
  const [dueDate, setDueDate] = createSignal('');
  const [priority, setPriority] = createSignal('normal');

  async function refresh() {
    try {
      setTasks(await app.listTasks());
    } catch (e) {
      app.fail('Could not load tasks', e);
    }
  }
  onMount(refresh);

  const counts = createMemo(() => {
    const c: Record<Bucket, number> = { all: 0, today: 0, upcoming: 0, overdue: 0, nodate: 0, completed: 0 };
    for (const t of tasks()) {
      const b = bucketOf(t);
      c[b]++;
      if (b !== 'completed') c.all++;
    }
    return c;
  });

  const shown = createMemo(() => {
    const b = bucket();
    const list = tasks().filter((t) => (b === 'all' ? !t.done : bucketOf(t) === b));
    const prio: Record<string, number> = { high: 0, normal: 1, low: 2 };
    return list.sort((a, c) => {
      if (a.due_at && c.due_at) return a.due_at.localeCompare(c.due_at);
      if (a.due_at) return -1;
      if (c.due_at) return 1;
      return (prio[a.priority] ?? 1) - (prio[c.priority] ?? 1) || c.created.localeCompare(a.created);
    });
  });

  async function addTask() {
    const title = newTitle().trim();
    if (!title) return;
    const due = dueDate() ? new Date(dueDate()).toISOString() : undefined;
    try {
      await app.createTask(title, due, priority());
      setNewTitle('');
      setDueDate('');
      await refresh();
    } catch (e) {
      app.fail('Could not add task', e);
    }
  }

  async function toggle(t: Task) {
    // optimistic
    setTasks((list) => list.map((x) => (x.id === t.id ? { ...x, done: !t.done } : x)));
    try {
      await app.toggleTask(t.id, !t.done);
      await refresh();
    } catch (e) {
      app.fail('Could not update task', e);
      await refresh();
    }
  }

  async function remove(t: Task) {
    try {
      await app.deleteTask(t.id);
      setTasks((list) => list.filter((x) => x.id !== t.id));
    } catch (e) {
      app.fail('Could not delete task', e);
    }
  }

  const noteTitle = (id?: string) => (id ? app.notes().find((n) => n.id === id)?.title || 'Untitled' : null);

  return (
    <section class="view" aria-label="Tasks">
      <div class="view-inner">
        <header style={{ 'margin-bottom': '16px' }}>
          <h1 class="text-h1">Tasks</h1>
          <div class="text-sm text-fg-muted">Plan your day across all notebooks.</div>
        </header>

        <div class="flex" style={{ gap: '6px', 'flex-wrap': 'wrap', 'margin-bottom': '16px' }} role="tablist">
          <For each={Object.keys(LABELS) as Bucket[]}>
            {(b) => (
              <button
                role="tab"
                aria-selected={bucket() === b}
                class={`btn btn-sm ${bucket() === b ? 'btn-primary' : 'btn-ghost'}`}
                onClick={() => setBucket(b)}
              >
                {LABELS[b]} <span style={{ opacity: 0.7 }}>{counts()[b]}</span>
              </button>
            )}
          </For>
        </div>

        <form
          class="card flex items-center"
          style={{ gap: '8px', 'margin-bottom': '16px', 'flex-wrap': 'wrap' }}
          onSubmit={(e) => {
            e.preventDefault();
            addTask();
          }}
        >
          <input class="input" style={{ flex: '1', 'min-width': '200px' }} placeholder="Add a task…" aria-label="Task title" value={newTitle()} onInput={(e) => setNewTitle(e.currentTarget.value)} />
          <input class="input" style={{ width: 'auto' }} type="datetime-local" aria-label="Due date" value={dueDate()} onInput={(e) => setDueDate(e.currentTarget.value)} />
          <select class="select" style={{ height: '36px' }} aria-label="Priority" value={priority()} onChange={(e) => setPriority(e.currentTarget.value)}>
            <option value="high">High</option>
            <option value="normal">Normal</option>
            <option value="low">Low</option>
          </select>
          <button class="btn btn-primary" type="submit" disabled={!newTitle().trim()}>
            Add task
          </button>
        </form>

        <div class="flex flex-col" style={{ gap: '6px' }}>
          <For each={shown()} fallback={<div class="empty-state" style={{ 'padding-top': '40px' }}>No {LABELS[bucket()].toLowerCase()} tasks.</div>}>
            {(t) => {
              const b = () => bucketOf(t);
              return (
                <div class="card flex items-center" style={{ gap: '12px', padding: '10px 12px' }}>
                  <input
                    type="checkbox"
                    style={{ width: '18px', height: '18px', 'accent-color': 'var(--accent-2, #6E8137)', cursor: 'pointer' }}
                    checked={t.done}
                    aria-label={`Mark "${t.title}" ${t.done ? 'not done' : 'done'}`}
                    onChange={() => toggle(t)}
                  />
                  <div style={{ flex: '1', 'min-width': '0' }}>
                    <div style={{ 'text-decoration': t.done ? 'line-through' : 'none', color: t.done ? 'var(--fg-muted)' : 'inherit' }}>{t.title}</div>
                    <div class="text-caption text-fg-muted flex items-center" style={{ gap: '8px', 'flex-wrap': 'wrap' }}>
                      <Show when={t.due_at}>
                        <span style={{ color: b() === 'overdue' ? 'var(--destructive)' : undefined }}>{fmtDue(t.due_at!)}</span>
                      </Show>
                      <Show when={t.priority && t.priority !== 'normal'}>
                        <span class="badge" style={{ height: '16px' }}>{t.priority}</span>
                      </Show>
                      <Show when={t.repeat_rule}>
                        <span>Repeats {t.repeat_rule}</span>
                      </Show>
                      <Show when={noteTitle(t.note_id)}>
                        <button style={{ 'text-decoration': 'underline', color: 'var(--accent-text)' }} onClick={() => app.openNote(t.note_id!)}>
                          {noteTitle(t.note_id)}
                        </button>
                      </Show>
                    </div>
                  </div>
                  <button class="icon-btn" title="Delete task" aria-label={`Delete task ${t.title}`} onClick={() => remove(t)}>
                    <IconTrash size={14} />
                  </button>
                </div>
              );
            }}
          </For>
        </div>
      </div>
    </section>
  );
}
