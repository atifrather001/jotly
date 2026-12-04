import { createMemo, createSignal, For, Show, createEffect } from 'solid-js';
import type { App, Template } from '../stores/app';
import { markdownToHtml } from '../lib/markdown';
import { IconSearch, IconTrash, IconX } from './Icons';

/** "New from template" picker: search, preview, use or delete a template. */
export function TemplatePicker(props: { app: App }) {
  const app = props.app;
  const [q, setQ] = createSignal('');
  const [selId, setSelId] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);

  const list = createMemo(() => {
    const needle = q().trim().toLowerCase();
    const all = [...app.templates()].sort((a, b) => Number(a.builtin) - Number(b.builtin) || a.name.localeCompare(b.name));
    return needle ? all.filter((t) => t.name.toLowerCase().includes(needle) || t.body.toLowerCase().includes(needle)) : all;
  });
  const mine = () => list().filter((t) => !t.builtin);
  const builtins = () => list().filter((t) => t.builtin);
  const selected = createMemo(() => list().find((t) => t.id === selId()) ?? list()[0]);

  createEffect(() => {
    if (!app.templatePickerOpen()) { setQ(''); setSelId(null); }
  });

  const preview = (t: Template) => {
    const now = new Date();
    const pad = (n: number) => String(n).padStart(2, '0');
    const body = t.body
      .replace(/\{\{date\}\}/g, `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`)
      .replace(/\{\{time\}\}/g, `${pad(now.getHours())}:${pad(now.getMinutes())}`)
      .replace(/\{\{title\}\}/g, t.name)
      .replace(/\{\{cursor\}\}/g, '');
    return markdownToHtml(body);
  };

  const close = () => app.setTemplatePickerOpen(false);

  async function use(t: Template | undefined) {
    if (!t || busy()) return;
    setBusy(true);
    try {
      await app.createNoteFromTemplate(t);
      close();
    } catch (e) {
      app.fail('Could not create note from template', e);
    } finally {
      setBusy(false);
    }
  }

  async function remove(t: Template) {
    const ok = await app.confirmAction(`Delete template "${t.name}"?`, { message: 'Notes already made from it are not affected.', confirmLabel: 'Delete', danger: true });
    if (!ok) return;
    try {
      await app.deleteTemplate(t.id);
      setSelId(null);
      app.toast('Template deleted', 'success');
    } catch (e) {
      app.fail('Could not delete template', e);
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.stopPropagation(); close(); return; }
    const l = list();
    if (!l.length) return;
    const i = Math.max(0, l.findIndex((t) => t.id === selected()?.id));
    if (e.key === 'ArrowDown') { e.preventDefault(); setSelId(l[Math.min(i + 1, l.length - 1)].id); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); setSelId(l[Math.max(i - 1, 0)].id); }
    else if (e.key === 'Enter') { e.preventDefault(); void use(selected()); }
  }

  const Item = (t: Template) => (
    <button
      class="tpl-item"
      classList={{ active: selected()?.id === t.id }}
      onClick={() => setSelId(t.id)}
      onDblClick={() => void use(t)}
    >
      {t.name}
    </button>
  );

  return (
    <Show when={app.templatePickerOpen()}>
      <div class="dialog-overlay about-overlay" onMouseDown={(e) => e.target === e.currentTarget && close()} onKeyDown={onKey}>
        <div class="tpl" role="dialog" aria-modal="true" aria-label="New note from template">
          <div class="about-titlebar">
            <span>New note from template</span>
            <button class="icon-btn" aria-label="Close" onClick={close}><IconX /></button>
          </div>
          <div class="tpl-body">
            <div class="tpl-side">
              <div style={{ position: 'relative', margin: '10px' }}>
                <span style={{ position: 'absolute', left: '8px', top: '7px', color: 'var(--fg-muted)' }}><IconSearch size={15} /></span>
                <input class="input input-sm" style={{ 'padding-left': '28px', width: '100%' }} placeholder="Find a template" value={q()} onInput={(e) => { setQ(e.currentTarget.value); setSelId(null); }} ref={(el) => setTimeout(() => el.focus())} />
              </div>
              <div class="tpl-list">
                <Show when={mine().length > 0}>
                  <div class="tpl-group">Your templates</div>
                  <For each={mine()}>{Item}</For>
                </Show>
                <Show when={builtins().length > 0}>
                  <div class="tpl-group">Built-in</div>
                  <For each={builtins()}>{Item}</For>
                </Show>
                <Show when={list().length === 0}>
                  <div class="p-3 text-sm text-fg-muted">No templates match.</div>
                </Show>
              </div>
            </div>
            <div class="tpl-main">
              <Show when={selected()} fallback={<div class="p-3 text-sm text-fg-muted">Pick a template.</div>}>
                {(t) => (
                  <>
                    <div class="tpl-preview ProseMirror" innerHTML={preview(t())} />
                    <div class="tpl-actions">
                      <Show when={!t().builtin}>
                        <button class="btn btn-sm btn-ghost" onClick={() => void remove(t())}><IconTrash size={14} /> Delete template</button>
                      </Show>
                      <span style={{ flex: '1' }} />
                      <button class="btn btn-sm btn-ghost" onClick={close}>Cancel</button>
                      <button class="btn btn-sm btn-primary" disabled={busy()} onClick={() => void use(t())}>Use template</button>
                    </div>
                  </>
                )}
              </Show>
            </div>
          </div>
        </div>
      </div>
    </Show>
  );
}
