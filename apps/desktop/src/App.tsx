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
import { useApp } from './stores/app';
import { setLocale } from './i18n';

export function App() {
  const app = useApp();
  const [onboarded, setOnboarded] = createSignal(isOnboarded());
  const [shortcutsOpen, setShortcutsOpen] = createSignal(false);

  onMount(() => {
    setLocale('en');
    const onKey = (e: KeyboardEvent) => {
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
    <Show when={!app.locked()} fallback={<LockScreen app={app} />}>
      <Show when={onboarded()} fallback={<Onboarding app={app} onDone={() => setOnboarded(true)} />}>
        <a href="#main" class="skip-link">
          Skip to content
        </a>
        <div class="app-shell">
          <Sidebar app={app} />
          <main id="main" class="contents" aria-label="Workspace">
            <Switch>
              <Match when={app.view() === 'home'}>
                <Home app={app} />
              </Match>
              <Match when={app.view() === 'notes'}>
                <div class="note-list">
                  <NoteList app={app} />
                </div>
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
          <CommandPalette app={app} />
          <Shortcuts open={shortcutsOpen()} onClose={() => setShortcutsOpen(false)} />
        </div>
      </Show>
    </Show>
  );
}
