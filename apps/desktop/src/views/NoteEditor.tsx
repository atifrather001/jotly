import { createSignal, Show, onMount } from 'solid-js';
import { useApp } from '../stores/app';
import { AttachmentPanel } from '../components/AttachmentPanel';
import { AudioRecorder } from '../components/AudioRecorder';
import { SketchPad } from '../components/SketchPad';
import { ShareDialog } from '../components/ShareDialog';
import { PresenceBar } from '../components/PresenceBar';
import { CommentsPanel } from '../components/CommentsPanel';
import { AiPanel } from '../components/AiPanel';

export function NoteEditor({ app }: { app: ReturnType<typeof useApp> }) {
  const [sharing, setSharing] = createSignal(false);
  const [aiOn, setAiOn] = createSignal(false);

  onMount(async () => {
    try {
      const s = await app.aiGetSettings();
      setAiOn(s.enabled);
    } catch {
      /* AI is optional */
    }
  });

  return (
    <div class="note-editor flex flex-col h-full p-6">
      <Show
        when={app.selectedNote()}
        fallback={
          <div class="flex-1 flex flex-col items-center justify-center text-fg-muted">
            <div>Select a note to edit</div>
          </div>
        }
      >
        {(note) => (
          <>
            <div class="flex items-center justify-between mb-1">
              <PresenceBar app={app} noteId={note().id} />
              <button class="btn btn-sm btn-ghost" onClick={() => setSharing(true)}>
                Share
              </button>
            </div>
            <div class="flex flex-col gap-2 mb-4">
              <h1
                class="text-h1 font-700 tracking-heading mb-1"
                contentEditable={true}
                onInput={(e) => {
                  const val = (e.target as HTMLElement).innerText;
                  app.updateNote(note().id, val, note().body_text, note().notebook_id, note().pinned);
                }}
                innerText={note().title || 'Untitled'}
              ></h1>
              <div class="flex items-center gap-4 text-xs text-fg-muted">
                <span>{new Date(note().updated).toLocaleString()}</span>
                <span>{note().notebook_id ? 'In notebook' : 'No notebook'}</span>
                <button class="btn btn-sm btn-ghost" onClick={() => app.setPinned(note().id, !note().pinned)}>
                  {note().pinned ? 'Unpin' : 'Pin'}
                </button>
                <button class="btn btn-sm btn-ghost" onClick={() => app.deleteNote(note().id)}>
                  Move to trash
                </button>
                <button class="btn btn-sm btn-ghost" onClick={() => app.encryptNote(note().id)}>
                  Encrypt
                </button>
                <button class="btn btn-sm btn-ghost" onClick={() => app.decryptNote(note().id)}>
                  Decrypt
                </button>
              </div>
            </div>

            <div
              class="flex-1 overflow-y-auto border border-border rounded-lg p-4 bg-surface text-sm leading-relaxed"
              contentEditable={true}
              onInput={(e) => {
                const val = (e.target as HTMLElement).innerText;
                app.updateNote(note().id, note().title, val, note().notebook_id, note().pinned);
              }}
              innerHTML={note().body_text.replace(/\n/g, '<br>') || '<span class="text-fg-muted">Start writing…</span>'}
            ></div>

            <CommentsPanel app={app} noteId={note().id} />
            <Show when={aiOn()}>
              <AiPanel app={app} noteId={note().id} />
            </Show>
            <AttachmentPanel app={app} noteId={note().id} />
            <AudioRecorder app={app} noteId={note().id} />
            <SketchPad app={app} noteId={note().id} />

            <Show when={sharing()}>
              <ShareDialog app={app} noteId={note().id} onClose={() => setSharing(false)} />
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}
