import { createSignal, For, Show, onMount } from 'solid-js';
import { useApp } from '../stores/app';

/** Presence bar: shows who else is editing this note and where. */
export function PresenceBar({ app, noteId }: { app: ReturnType<typeof useApp>; noteId: string }) {
  let timer: ReturnType<typeof setInterval> | undefined;
  onMount(() => {
    // Announce ourselves and poll peers (presence is ephemeral/best-effort).
    app.setPresence(noteId, 1, 'You', '#6E8137', 0);
    app.loadPresence(noteId);
    timer = setInterval(() => app.loadPresence(noteId), 2000);
    return () => { if (timer) clearInterval(timer); };
  });

  return (
    <div class="flex items-center gap-2 text-caption text-fg-muted">
      <Show when={app.presence().length > 0} fallback={<span>Only you here</span>}>
        <For each={app.presence()}>
          {(p) => (
            <span class="badge" style={{ 'border-color': p.color }}>
              <span style={{ width: '8px', height: '8px', 'border-radius': '4px', background: p.color, display: 'inline-block', 'margin-right': '4px' }}></span>
              {p.user_name} · {p.cursor}
            </span>
          )}
        </For>
      </Show>
    </div>
  );
}
