import { createEffect, createSignal, For, Show, on, onMount } from 'solid-js';
import { useApp } from '../stores/app';

interface Attachment {
  id: string;
  note_id?: string;
  hash: string;
  mime: string;
  size: number;
  filename: string;
  ocr_status: string;
  ocr_text?: string;
  created: string;
}

/**
 * Attachment panel: list a note's attachments, add files (content-addressed
 * storage in Rust), run OCR/text extraction, and drag-drop.
 */
export function AttachmentPanel({ app, noteId }: { app: ReturnType<typeof useApp>; noteId: string }) {
  const [items, setItems] = createSignal<Attachment[]>([]);
  const [busy, setBusy] = createSignal(false);
  const [dragging, setDragging] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  async function refresh() {
    try {
      const list: Attachment[] = await app.listAttachments(noteId);
      setItems(list);
    } catch (e) {
      setError(String(e));
    }
  }

  onMount(refresh);
  // Files added or removed on another computer (shared notebook).
  createEffect(on(app.remoteChange, (rc) => rc.ids.includes(noteId) && void refresh(), { defer: true }));

  async function addFiles(files: FileList | File[]) {
    setBusy(true);
    setError(null);
    try {
      for (const file of Array.from(files)) {
        const buf = new Uint8Array(await file.arrayBuffer());
        await app.addAttachment(noteId, file.name, file.type || 'application/octet-stream', Array.from(buf));
      }
      await refresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function runOcr() {
    setBusy(true);
    try {
      await app.runPendingOcr();
      await refresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  function humanSize(n: number) {
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
    return `${(n / 1024 / 1024).toFixed(1)} MB`;
  }

  return (
    <section class="card" style={{ 'margin-top': '12px' }}>
      <div class="flex items-center justify-between mb-3">
        <div class="font-medium text-sm">Attachments</div>
        <div class="flex gap-2">
          <label class="btn btn-sm btn-ghost" style={{ cursor: 'pointer' }}>
            + Add file
            <input
              type="file"
              multiple
              style={{ display: 'none' }}
              onChange={(e) => e.currentTarget.files && addFiles(e.currentTarget.files)}
            />
          </label>
          <button class="btn btn-sm btn-ghost" disabled={busy()} onClick={runOcr}>
            {busy() ? 'Working…' : 'Run OCR'}
          </button>
        </div>
      </div>

      <div
        class="border border-border rounded-lg p-3 text-sm text-fg-muted"
        style={{ 'border-style': dragging() ? 'dashed' : 'solid' }}
        onDragOver={(e) => { e.preventDefault(); setDragging(true); }}
        onDragLeave={() => setDragging(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragging(false);
          if (e.dataTransfer?.files) addFiles(e.dataTransfer.files);
        }}
      >
        Drag files here or use “Add file”.
      </div>

      <Show when={error()}>
        <div class="text-caption" style={{ color: 'var(--destructive)' }}>{error()}</div>
      </Show>

      <ul class="list-none divide-y divide-border mt-3">
        <For each={items()}>
          {(a) => (
            <li class="p-2 text-sm flex items-center justify-between">
              <div class="flex flex-col">
                <span class="font-medium">{a.filename}</span>
                <span class="text-caption text-fg-muted">
                  {a.mime} · {humanSize(a.size)} · OCR: {a.ocr_status}
                </span>
              </div>
              <div class="flex gap-2">
                <Show when={a.mime === 'application/pdf'}>
                  <button class="btn btn-sm btn-ghost" onClick={() => app.extractPdfText(a.id).then(refresh)}>
                    Extract PDF text
                  </button>
                </Show>
              </div>
            </li>
          )}
        </For>
        <Show when={items().length === 0}>
          <li class="p-2 text-sm text-fg-muted">No attachments yet.</li>
        </Show>
      </ul>
    </section>
  );
}
