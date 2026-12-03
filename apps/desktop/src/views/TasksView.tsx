import { createSignal, For, Show, onMount } from 'solid-js';
import { useApp } from '../stores/app';

interface Task {
  id: string;
  note_id?: string;
  title: string;
  done: boolean;
  due_at?: string;
  priority: string;
  repeat_rule?: string;
}

type Bucket = 'today' | 'upcoming' | 'overdue';

export function TasksView({ app }: { app: ReturnType<typeof useApp> }) {
  const [bucket, setBucket] = createSignal<Bucket>('today');
  const [tasks, setTasks] = createSignal<Task[]>([]);
  const [newTitle, setNewTitle] = createSignal('');
  const [dueDate, setDueDate] = createSignal('');

  async function refresh() {
    const list: Task[] = await app.listTasksBucket(bucket());
    setTasks(list);
  }

  onMount(refresh);

  async function addTask() {
    const title = newTitle().trim();
    if (!title) return;
    const due = dueDate() ? new Date(dueDate()).toISOString() : undefined;
    await app.createTask(title, due, 'normal');
    setNewTitle('');
    setDueDate('');
    await refresh();
  }

  async function toggle(t: Task) {
    await app.toggleTask(t.id, !t.done);
    await refresh();
  }

  return (
    <main class="flex flex-col h-full p-6">
      <header class="mb-4 flex items-center justify-between">
        <div>
          <h1 class="text-h1 font-700 mb-1">Tasks</h1>
          <div class="text-sm text-fg-muted">Today, upcoming and overdue across your notebooks.</div>
        </div>
        <div class="flex gap-2">
          <For each={(['today', 'upcoming', 'overdue'] as Bucket[])}>
            {(b) => (
              <button
                class={`btn btn-sm ${bucket() === b ? 'btn-primary' : 'btn-ghost'}`}
                onClick={() => { setBucket(b); refresh(); }}
              >
                {b[0].toUpperCase() + b.slice(1)}
              </button>
            )}
          </For>
        </div>
      </header>

      <div class="flex gap-2 mb-4">
        <input class="input flex-1" placeholder="New task title…" value={newTitle()} onInput={(e) => setNewTitle(e.currentTarget.value)}
               onKeyDown={(e) => { if (e.key === 'Enter') addTask(); }} />
        <input class="input" type="datetime-local" value={dueDate()} onInput={(e) => setDueDate(e.currentTarget.value)} />
        <button class="btn btn-primary" onClick={addTask}>Add task</button>
      </div>

      <div class="flex-1 overflow-y-auto">
        <Show when={tasks().length === 0}>
          <div class="p-6 text-center text-fg-muted">No {bucket()} tasks.</div>
        </Show>
        <ul class="list-none divide-y divide-border">
          <For each={tasks()}>
            {(t) => (
              <li class="p-3 flex items-center justify-between">
                <label class="flex items-center gap-3 cursor-pointer">
                  <input type="checkbox" checked={t.done} onChange={() => toggle(t)} />
                  <span class={t.done ? 'text-fg-muted line-through' : ''}>{t.title}</span>
                </label>
                <span class="text-caption text-fg-muted">
                  {t.due_at ? new Date(t.due_at).toLocaleString() : 'no due date'}
                  {t.repeat_rule ? ` · ${t.repeat_rule}` : ''}
                </span>
              </li>
            )}
          </For>
        </ul>
      </div>
    </main>
  );
}
