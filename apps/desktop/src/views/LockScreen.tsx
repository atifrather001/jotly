import { createSignal } from 'solid-js';
import type { App } from '../stores/app';
import { errorMessage } from '../lib/api';

/**
 * Lock screen shown when the library is locked. Entering the passphrase
 * derives the session key (Argon2id) in the Rust core.
 */
export function LockScreen(props: { app: App }) {
  const app = props.app;
  const [passphrase, setPassphrase] = createSignal('');
  const [error, setError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);

  async function unlock() {
    if (!passphrase()) return;
    setBusy(true);
    setError(null);
    try {
      await app.unlockLibrary(passphrase());
      setPassphrase('');
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div class="flex flex-col items-center justify-center h-full" style={{ background: 'var(--bg)' }}>
      <div class="card" style={{ width: '360px' }}>
        <div class="flex items-center gap-2 mb-4">
          <div style={{ width: '28px', height: '28px', 'border-radius': '6px', background: 'var(--gradient-primary)' }}></div>
          <span style={{ 'font-weight': 700, 'font-size': '18px' }}>Jotly</span>
        </div>
        <div class="text-sm text-fg-muted mb-3">Library locked. Enter your passphrase to unlock.</div>
        <input
          class="input mb-2"
          type="password"
          placeholder="Passphrase"
          value={passphrase()}
          onInput={(e) => setPassphrase(e.currentTarget.value)}
          onKeyDown={(e) => { if (e.key === 'Enter') unlock(); }}
          autofocus
        />
        {error() ? <div class="text-caption" style={{ color: 'var(--destructive)' }}>{error()}</div> : null}
        <button class="btn btn-primary w-full mt-2" onClick={unlock} disabled={busy()}>
          {busy() ? 'Unlocking…' : 'Unlock'}
        </button>
        <div class="text-caption text-fg-muted mt-3">
          Keys are derived locally (Argon2id) and never leave the device.
        </div>
      </div>
    </div>
  );
}
