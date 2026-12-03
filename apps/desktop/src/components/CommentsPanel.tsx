import { createSignal, For, Show, onMount } from 'solid-js';
import { useApp } from '../stores/app';

/** Comments panel anchored to the note (with optional text range). */
export function CommentsPanel({ app, noteId }: { app: ReturnType<typeof useApp>; noteId: string }) {
  const [body, setBody] = createSignal('');
  const [author, setAuthor] = createSignal('You');

  onMount(() => app.loadComments(noteId));

  async function add() {
    const text = body().trim();
    if (!text) return;
    await app.addComment(noteId, author(), text);
    setBody('');
  }

  return (
    <section class="card" style={{ 'margin-top': '12px' }}>
      <div class="font-medium text-sm mb-2">Comments</div>
      <div class="flex gap-2 mb-3">
        <input class="input" style={{ 'max-width': '120px' }} value={author()} onInput={(e) => setAuthor(e.currentTarget.value)} />
        <input class="input" placeholder="Add a comment…" value={body()} onInput={(e) => setBody(e.currentTarget.value)}
               onKeyDown={(e) => { if (e.key === 'Enter') add(); }} />
        <button class="btn btn-sm btn-primary" onClick={add}>Post</button>
      </div>
      <ul class="list-none divide-y divide-border">
        <For each={app.comments()}>
          {(c) => (
            <li class="p-2 text-sm">
              <div class="flex items-center justify-between">
                <span class="font-medium">{c.author}</span>
                <span class="flex items-center gap-2">
                  <span class="text-caption text-fg-muted">{new Date(c.created).toLocaleTimeString()}</span>
                  <button class="btn btn-sm btn-ghost" onClick={() => app.resolveComment(c.id, !c.resolved)}>
                    {c.resolved ? 'Reopen' : 'Resolve'}
                  </button>
                </span>
              </div>
              <div class={c.resolved ? 'text-fg-muted line-through' : ''}>{c.body}</div>
              <Show when={c.range_start !== undefined}>
                <div class="text-caption text-fg-muted">range {c.range_start}–{c.range_end}</div>
              </Show>
            </li>
          )}
        </For>
        <Show when={app.comments().length === 0}>
          <li class="p-2 text-sm text-fg-muted">No comments yet.</li>
        </Show>
      </ul>
    </section>
  );
}
