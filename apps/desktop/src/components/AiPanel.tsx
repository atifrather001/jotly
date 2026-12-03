import { createSignal, Show } from 'solid-js';
import { useApp } from '../stores/app';

type Feature = 'summarize' | 'action_items' | 'suggest_tags';

const LABELS: Record<Feature, string> = {
  summarize: 'Summarize',
  action_items: 'Extract action items',
  suggest_tags: 'Suggest tags',
};

/**
 * Optional AI assistant panel. Off by default; each action is guarded in Rust
 * (master switch, per-feature opt-in, encrypted notes, context budget) before
 * anything is sent to the user's configured endpoint.
 */
export function AiPanel({ app, noteId }: { app: ReturnType<typeof useApp>; noteId: string }) {
  const [result, setResult] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [lastFeature, setLastFeature] = createSignal<Feature | null>(null);

  async function run(feature: Feature) {
    setBusy(true);
    setError(null);
    setResult('');
    setLastFeature(feature);
    try {
      const prompt = await app.aiBuildPrompt(feature, noteId);
      // The user's own endpoint (local model or their API key).
      const resp = await fetch(`${prompt.base_url.replace(/\/$/, '')}/chat/completions`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          model: prompt.model,
          messages: [
            { role: 'system', content: prompt.system },
            { role: 'user', content: prompt.user },
          ],
          temperature: 0.2,
        }),
      });
      if (!resp.ok) throw new Error(`provider returned ${resp.status}`);
      const data = await resp.json();
      const content = data?.choices?.[0]?.message?.content;
      if (!content) throw new Error('empty response');
      setResult(content);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function apply() {
    const f = lastFeature();
    if (!f || !result()) return;
    try {
      if (f === 'suggest_tags') {
        const tags = await app.aiApplyTags(noteId, result());
        setResult(`Applied tags: ${tags.join(', ')}`);
      } else if (f === 'action_items') {
        const items = await app.aiApplyActionItems(noteId, result());
        setResult(`Created ${items.length} task(s).`);
      }
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <section class="card" style={{ 'margin-top': '12px' }}>
      <div class="flex items-center justify-between mb-2">
        <div class="font-medium text-sm">AI assistant</div>
        <span class="badge">optional · local</span>
      </div>
      <div class="flex gap-2">
        {(Object.keys(LABELS) as Feature[]).map((f) => (
          <button class="btn btn-sm btn-ghost" disabled={busy()} onClick={() => run(f)}>{LABELS[f]}</button>
        ))}
      </div>
      <Show when={busy()}>
        <div class="text-caption text-fg-muted mt-2">Thinking…</div>
      </Show>
      <Show when={error()}>
        <div class="text-caption mt-2" style={{ color: 'var(--destructive)' }}>{error()}</div>
      </Show>
      <Show when={result()}>
        <pre class="text-caption mt-2 p-2 rounded" style={{ background: 'var(--surface-2)', 'white-space': 'pre-wrap' }}>{result()}</pre>
        <Show when={lastFeature() !== 'summarize'}>
          <button class="btn btn-sm btn-primary mt-2" onClick={apply}>Apply</button>
        </Show>
      </Show>
    </section>
  );
}
