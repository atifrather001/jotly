import { AboutDialog } from './components/About';
import { EmailDialog } from './components/EmailDialog';
import { TemplatePicker } from './components/TemplatePicker';
import { SharedNotebookDialog } from './components/SharedNotebookDialog';
import { ResizeHandle } from './components/ResizeHandle';
import { Show, Switch, Match, createSignal, onMount, onCleanup } from 'solid-js';

// Views
import { Sidebar } from './views/Sidebar';
import { NoteList } from './views/NoteList';
import { NoteEditor } from './views/NoteEditor';
import { Home } from './views/Home';
import { Trash } from './views/Trash';
import { SearchView } from './views/SearchView';
import { TasksView } from './views/TasksView';
import { SettingsView } from './views/SettingsView';
import { LockScreen } from './views/LockScreen';
import { Onboarding, isOnboarded } from './views/Onboarding';
import { CommandPalette } from './components/CommandPalette';
import { Shortcuts } from './components/Shortcuts';
import { DialogHost, ToastHost } from './components/Overlays';
import { IconInfo, IconSettings } from './components/Icons';
import { useApp } from './stores/app';
import { listen } from '@tauri-apps/api/event';
import { setLocale } from './i18n';

export function App() {
  const app = useApp();
  const [onboarded, setOnboarded] = createSignal(isOnboarded());
  const [shortcutsOpen, setShortcutsOpen] = createSignal(false);

  onMount(() => {
    setLocale('en');
    app.loadAll();
    app.loadTemplates();
    // Another computer saved newer notes to the shared backup folder?
    window.setTimeout(() => {
      app.cloudBackupStatus().then((st) => {
        if (st.newer_from) {
          app.toast(`Newer notes from ${st.newer_from.device_name} are in your backup folder (${new Date(st.newer_from.at).toLocaleString()}).`, 'info', {
            label: 'Review',
            run: () => app.setView('settings'),
          });
        }
      }).catch(() => {});
    }, 1500);
    app.refreshLockStatus().catch(() => {});
    // macOS app menu → "About Jotly" opens our own About window.
    let unlistenAbout: (() => void) | undefined;
    listen('open-about', () => app.openAbout())
      .then((un) => (unlistenAbout = un))
      .catch(() => {});
    onCleanup(() => unlistenAbout?.());
    const activity = () => app.touchActivity();
    const actTimer = window.setInterval(() => app.checkAutoLock().catch(() => {}), 30_000);
    window.addEventListener('keydown', activity, { passive: true });
    window.addEventListener('mousedown', activity, { passive: true });
    onCleanup(() => {
      clearInterval(actTimer);
      window.removeEventListener('keydown', activity);
      window.removeEventListener('mousedown', activity);
    });
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      if (mod && !e.shiftKey && e.key.toLowerCase() === 'n') {
        e.preventDefault();
        app.createNote('', '');
        return;
      }
      if (mod && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'n') {
        e.preventDefault();
        app.openTemplatePicker();
        return;
      }
      if (mod && !e.shiftKey && !e.altKey && e.key === ',') {
        e.preventDefault();
        app.setView('settings');
        return;
      }
      if (mod && !e.shiftKey && !e.altKey && /^[1-9]$/.test(e.key)) {
        const nb = app.notebooks()[Number(e.key) - 1];
        if (nb) {
          e.preventDefault();
          app.openFilter({ kind: 'notebook', id: nb.id });
        }
        return;
      }
      const target = e.target as HTMLElement | null;
      const typing =
        target &&
        (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable);
      if (e.key === '?' && !typing) {
        e.preventDefault();
        setShortcutsOpen((o) => !o);
      }
    };
    window.addEventListener('keydown', onKey);
    onCleanup(() => window.removeEventListener('keydown', onKey));
  });

  return (
    <>
      <Show when={!app.locked()} fallback={<LockScreen app={app} />}>
      <Show when={onboarded()} fallback={<Onboarding app={app} onDone={() => setOnboarded(true)} />}>
        <a href="#main" class="skip-link">
          Skip to content
        </a>
        <div class="app-shell">
          <Sidebar app={app} />
          <ResizeHandle cssVar="--sidebar-width" storageKey="jotly.sidebarWidth" min={180} max={480} label="Resize sidebar" />
          <main id="main" class="contents" aria-label="Workspace">
            <Switch>
              <Match when={app.view() === 'home'}>
                <Home app={app} />
              </Match>
              <Match when={app.view() === 'notes'}>
                <div class="note-list">
                  <NoteList app={app} />
                </div>
                <ResizeHandle cssVar="--note-list-width" storageKey="jotly.noteListWidth" min={240} max={640} label="Resize note list" />
                <NoteEditor app={app} />
              </Match>
              <Match when={app.view() === 'tasks'}>
                <TasksView app={app} />
              </Match>
              <Match when={app.view() === 'search'}>
                <SearchView app={app} />
              </Match>
              <Match when={app.view() === 'trash'}>
                <Trash app={app} />
              </Match>
              <Match when={app.view() === 'settings'}>
                <SettingsView app={app} />
              </Match>
            </Switch>
          </main>
          {/* Settings and About live in the top-right corner of the window. */}
          <div class="app-corner" role="toolbar" aria-label="App">
            <button class="icon-btn" title="About Jotly" aria-label="About Jotly" onClick={() => app.openAbout()}>
              <IconInfo size={18} />
            </button>
            <button
              class="icon-btn"
              classList={{ active: app.view() === 'settings' }}
              title="Settings"
              aria-label="Settings"
              aria-pressed={app.view() === 'settings'}
              onClick={() => app.setView('settings')}
            >
              <IconSettings size={18} />
            </button>
          </div>
          <CommandPalette app={app} />
          <Shortcuts open={shortcutsOpen()} onClose={() => setShortcutsOpen(false)} />
        </div>
        </Show>
      </Show>
      <AboutDialog app={app} />
      <EmailDialog app={app} />
      <TemplatePicker app={app} />
      <SharedNotebookDialog app={app} />
      <DialogHost app={app} />
      <ToastHost app={app} />
    </>
  );
}
