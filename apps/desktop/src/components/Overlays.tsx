import { For, Show, createEffect, createSignal, type JSX } from 'solid-js';
import type { App } from '../stores/app';
import { IconX } from './Icons';

/** In-app prompt/confirm dialog (window.prompt/confirm are unavailable in Tauri webviews). */
export function DialogHost(props: { app: App }) {
  const [value, setValue] = createSignal('');
  let inputRef: HTMLInputElement | undefined;
  let okRef: HTMLButtonElement | undefined;

  createEffect(() => {
    const d = props.app.dialog();
    if (!d) return;
    setValue(d.value ?? '');
    queueMicrotask(() => {
      if (d.kind === 'prompt' && inputRef) {
        inputRef.focus();
        inputRef.select();
      } else okRef?.focus();
    });
  });

  return (
    <Show when={props.app.dialog()}>
      {(d) => {
        const submit = () => {
          if (d().kind === 'prompt') {
            const v = value().trim();
            d().resolve(v ? v : null);
          } else d().resolve(true);
        };
        const cancel = () => d().resolve(d().kind === 'prompt' ? null : false);
        return (
          <div
            class="dialog-overlay"
            onMouseDown={(e) => e.target === e.currentTarget && cancel()}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                e.stopPropagation();
                cancel();
              }
            }}
          >
            <form
              class="dialog"
              role="dialog"
              aria-modal="true"
              aria-labelledby="dlg-title"
              onSubmit={(e) => {
                e.preventDefault();
                submit();
              }}
            >
              <h2 id="dlg-title">{d().title}</h2>
              <Show when={d().message}>
                <p>{d().message}</p>
              </Show>
              <Show when={d().kind === 'prompt'}>
                <input
                  ref={inputRef}
                  class="input"
                  type={d().password ? 'password' : 'text'}
                  value={value()}
                  placeholder={d().placeholder ?? ''}
                  onInput={(e) => setValue(e.currentTarget.value)}
                  aria-label={d().title}
                />
              </Show>
              <div class="dialog-actions">
                <button type="button" class="btn btn-ghost" onClick={cancel}>
                  Cancel
                </button>
                <button
                  ref={okRef}
                  type="submit"
                  class={d().danger ? 'btn btn-destructive' : 'btn btn-primary'}
                  disabled={d().kind === 'prompt' && !value().trim()}
                >
                  {d().confirmLabel ?? (d().kind === 'prompt' ? 'Save' : 'OK')}
                </button>
              </div>
            </form>
          </div>
        );
      }}
    </Show>
  );
}

export function ToastHost(props: { app: App }) {
  return (
    <div class="toast-host" role="status" aria-live="polite">
      <For each={props.app.toasts()}>
        {(t) => (
          <div class={`toast ${t.kind}`}>
            <span class="flex-1">{t.text}</span>
            <Show when={t.action}>
              <button class="toast-action" onClick={() => { props.app.dismissToast(t.id); t.action!.run(); }}>{t.action!.label}</button>
            </Show>
            <button class="icon-btn" style={{ width: '20px', height: '20px' }} aria-label="Dismiss" onClick={() => props.app.dismissToast(t.id)}>
              <IconX size={14} />
            </button>
          </div>
        )}
      </For>
    </div>
  );
}

/** Small click-outside dropdown. */
export function Dropdown(props: {
  trigger: (open: () => void, isOpen: boolean) => JSX.Element;
  children: (close: () => void) => JSX.Element;
  align?: 'left' | 'right';
}) {
  const [open, setOpen] = createSignal(false);
  let ref: HTMLDivElement | undefined;
  const onDoc = (e: MouseEvent) => {
    if (ref && !ref.contains(e.target as Node)) close();
  };
  const onKey = (e: KeyboardEvent) => e.key === 'Escape' && close();
  function close() {
    setOpen(false);
    document.removeEventListener('mousedown', onDoc);
    document.removeEventListener('keydown', onKey);
  }
  function toggle() {
    if (open()) return close();
    setOpen(true);
    document.addEventListener('mousedown', onDoc);
    document.addEventListener('keydown', onKey);
  }
  return (
    <div ref={ref} style={{ position: 'relative', display: 'inline-block' }}>
      {props.trigger(toggle, open())}
      <Show when={open()}>
        <div class="menu" role="menu" style={props.align === 'left' ? { left: '0' } : { right: '0' }}>
          {props.children(close)}
        </div>
      </Show>
    </div>
  );
}
