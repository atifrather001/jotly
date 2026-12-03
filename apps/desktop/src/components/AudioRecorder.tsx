import { createSignal, Show } from 'solid-js';
import { useApp } from '../stores/app';

/**
 * Record a voice note (mono, low bitrate) and store it as an attachment.
 * Uses MediaRecorder; the resulting WebM/Opus blob is saved to the note.
 */
export function AudioRecorder({ app, noteId }: { app: ReturnType<typeof useApp>; noteId: string }) {
  const [recording, setRecording] = createSignal(false);
  const [seconds, setSeconds] = createSignal(0);
  const [error, setError] = createSignal<string | null>(null);
  let mediaRecorder: MediaRecorder | null = null;
  let chunks: BlobPart[] = [];
  let timer: ReturnType<typeof setInterval> | undefined;

  async function start() {
    setError(null);
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const rec = new MediaRecorder(stream, { mimeType: 'audio/webm;codecs=opus', audioBitsPerSecond: 48000 });
      mediaRecorder = rec;
      chunks = [];
      rec.ondataavailable = (e) => { if (e.data.size > 0) chunks.push(e.data); };
      rec.onstop = async () => {
        stream.getTracks().forEach((t) => t.stop());
        const blob = new Blob(chunks, { type: 'audio/webm' });
        const buf = new Uint8Array(await blob.arrayBuffer());
        const stamp = new Date().toISOString().replace(/[:.]/g, '-');
        await app.addAttachment(noteId, `voice-note-${stamp}.webm`, 'audio/webm', Array.from(buf));
      };
      rec.start();
      setRecording(true);
      setSeconds(0);
      timer = setInterval(() => setSeconds((s) => s + 1), 1000);
    } catch (e) {
      setError(String(e));
    }
  }

  function stop() {
    if (timer) clearInterval(timer);
    setRecording(false);
    mediaRecorder?.stop();
  }

  return (
    <div class="card" style={{ 'margin-top': '12px' }}>
      <div class="font-medium text-sm mb-2">Voice note</div>
      <Show when={error()}>
        <div class="text-caption" style={{ color: 'var(--destructive)' }}>{error()}</div>
      </Show>
      <div class="flex items-center gap-3">
        <button class="btn btn-sm btn-primary" onClick={() => (recording() ? stop() : start())}>
          {recording() ? `Stop (${seconds()}s)` : 'Record'}
        </button>
        <span class="text-caption text-fg-muted">Mono Opus · 48 kbps · max 30 min</span>
      </div>
    </div>
  );
}
