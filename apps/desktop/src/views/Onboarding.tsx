import { createSignal, Show } from 'solid-js';
import { useApp } from '../stores/app';
import { t, setLocale } from '../i18n';

const ONBOARDED_KEY = 'jotly.onboarded';

export function isOnboarded(): boolean {
  try {
    return localStorage.getItem(ONBOARDED_KEY) === '1';
  } catch {
    return true;
  }
}

export function markOnboarded() {
  try {
    localStorage.setItem(ONBOARDED_KEY, '1');
  } catch {
    /* ignore */
  }
}

/** 3-step first run: theme → first notebook → import / start. No forced account. */
export function Onboarding({ app, onDone }: { app: ReturnType<typeof useApp>; onDone: () => void }) {
  const [step, setStep] = createSignal(0);
  const [theme, setTheme] = createSignal<'dark' | 'light' | 'system'>('dark');
  const [notebookName, setNotebookName] = createSignal('My notebook');
  const [busy, setBusy] = createSignal(false);

  function applyTheme(choice: 'dark' | 'light' | 'system') {
    setTheme(choice);
    const resolved = choice === 'system'
      ? (window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
      : choice;
    app.setTheme(resolved); // persists the choice for the rest of the app
  }

  async function finish() {
    setBusy(true);
    try {
      if (notebookName().trim()) {
        await app.createNotebook(notebookName().trim());
      }
    } catch {
      /* the notebook may already exist; first run should never block */
    } finally {
      markOnboarded();
      setBusy(false);
      onDone();
    }
  }

  return (
    <div class="flex items-center justify-center h-full" style={{ background: 'var(--gradient-surface)' }}>
      <div class="card" style={{ width: '460px' }}>
        <div class="flex items-center gap-2 mb-4">
          <img src="/jotly-logo.png" alt="" width="34" height="34" style={{ 'border-radius': '8px' }} />
          <span style={{ 'font-weight': 700, 'font-size': '20px', 'letter-spacing': '-0.01em' }}>{t('app.name')}</span>
          <span class="badge" style={{ 'margin-left': 'auto' }}>{step() + 1} / 3</span>
        </div>

        <Show when={step() === 0}>
          <h2 class="text-h2 font-700 mb-2">{t('onboarding.welcomeTitle')}</h2>
          <p class="text-sm text-fg-muted mb-4">{t('onboarding.welcomeBody')}</p>
        </Show>

        <Show when={step() === 1}>
          <h2 class="text-h2 font-700 mb-2">{t('onboarding.themeTitle')}</h2>
          <p class="text-sm text-fg-muted mb-3">{t('onboarding.themeBody')}</p>
          <div class="flex gap-2">
            <button class={`btn ${theme() === 'dark' ? 'btn-primary' : 'btn-ghost'}`} onClick={() => applyTheme('dark')}>{t('onboarding.themeDark')}</button>
            <button class={`btn ${theme() === 'light' ? 'btn-primary' : 'btn-ghost'}`} onClick={() => applyTheme('light')}>{t('onboarding.themeLight')}</button>
            <button class={`btn ${theme() === 'system' ? 'btn-primary' : 'btn-ghost'}`} onClick={() => applyTheme('system')}>{t('onboarding.themeSystem')}</button>
          </div>
        </Show>

        <Show when={step() === 2}>
          <h2 class="text-h2 font-700 mb-2">{t('onboarding.startTitle')}</h2>
          <p class="text-sm text-fg-muted mb-3">{t('onboarding.startBody')}</p>
          <label class="text-sm text-fg-muted">{t('onboarding.createNotebook')}</label>
          <input class="input mt-1 mb-3" value={notebookName()} onInput={(e) => setNotebookName(e.currentTarget.value)} />
          <button class="btn btn-ghost btn-sm" onClick={onDone}>{t('onboarding.import')}</button>
        </Show>

        <div class="flex justify-between items-center mt-5">
          <button class="btn btn-sm btn-ghost" onClick={() => { markOnboarded(); onDone(); }}>{t('onboarding.skip')}</button>
          <div class="flex gap-2">
            <Show when={step() > 0}>
              <button class="btn btn-sm btn-ghost" onClick={() => setStep(step() - 1)}>{t('action.back')}</button>
            </Show>
            <Show when={step() < 2}>
              <button class="btn btn-sm btn-primary" onClick={() => setStep(step() + 1)}>{t('action.next')}</button>
            </Show>
            <Show when={step() === 2}>
              <button class="btn btn-sm btn-primary" disabled={busy()} onClick={finish}>{t('onboarding.finish')}</button>
            </Show>
          </div>
        </div>
        <div class="text-caption text-fg-muted mt-3">{t('app.fullName')}</div>
      </div>
    </div>
  );
}

/** Keyboard shortcut cheat sheet, opened with `?`. */
export const SHORTCUTS: [string, string][] = [
  ['⌘K / Ctrl+K', 'Command palette / search'],
  ['⌘N / Ctrl+N', 'New note'],
  ['⌘S / Ctrl+S', 'Save (autosaves continuously)'],
  ['⌘, / Ctrl+,', 'Settings'],
  ['⌘Z / Ctrl+Z', 'Undo'],
  ['⇧⌘Z / Ctrl+Shift+Z', 'Redo'],
  ['⌘F / Ctrl+F', 'Find in note'],
  ['?', 'Keyboard shortcuts'],
  ['Esc', 'Close dialog'],
  ['⇧⌘N / Ctrl+Shift+N', 'New note from template'],
  ['Enter / Shift+Enter', 'Next / previous match (in Find)'],
  ['⌘-click / Ctrl-click', 'Select several notes'],
  ['Shift-click', 'Select a range of notes'],
  ['⌘A / Ctrl+A (in note list)', 'Select all notes'],
  ['Delete (in note list)', 'Move selected notes to trash'],
  ['⌘1…9 / Ctrl+1…9', 'Switch notebook'],
];
