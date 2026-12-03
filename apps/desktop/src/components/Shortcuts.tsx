import { For, Show } from 'solid-js';
import { SHORTCUTS } from '../views/Onboarding';
import { t } from '../i18n';

/** Keyboard shortcut cheat sheet overlay (opened with `?`). */
export function Shortcuts({ open, onClose }: { open: boolean; onClose: () => void }) {
  return (
    <Show when={open}>
      <div class="modal-overlay" onClick={onClose} role="presentation">
        <div
          class="glass-panel p-6"
          style={{ width: '440px', margin: '12vh auto 0' }}
          role="dialog"
          aria-modal="true"
          aria-label={t('shortcuts.title')}
          onClick={(e) => e.stopPropagation()}
        >
          <div class="flex items-center justify-between mb-3">
            <div class="font-medium">{t('shortcuts.title')}</div>
            <button class="btn btn-sm btn-ghost" aria-label={t('shortcuts.close')} onClick={onClose}>✕</button>
          </div>
          <ul class="list-none divide-y divide-border">
            <For each={SHORTCUTS}>
              {([keys, label]) => (
                <li class="flex items-center justify-between py-2 text-sm">
                  <span class="text-fg-muted">{label}</span>
                  <kbd class="badge" style={{ 'font-family': 'var(--font-mono)' }}>{keys}</kbd>
                </li>
              )}
            </For>
          </ul>
        </div>
      </div>
    </Show>
  );
}
