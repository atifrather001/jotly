import { createSignal, For, Show } from 'solid-js';
import type { App } from '../stores/app';
import { MAILTO_LIMIT, parseRecipients, type MailProvider } from '../lib/mail';

const PROVIDERS: { id: MailProvider; label: string; hint: string }[] = [
  { id: 'default', label: 'My email app', hint: 'The app your computer uses for email links (Mail, Outlook…)' },
  { id: 'gmail', label: 'Gmail', hint: 'Opens Gmail in your web browser' },
  { id: 'outlook', label: 'Outlook.com', hint: 'Opens Outlook on the web in your browser' },
];

/** "Email note…": ask who to send to and with which mail service, then open a ready-to-send email. */
export function EmailDialog(props: { app: App }) {
  return (
    <Show when={props.app.emailDraft()} keyed>
      {(draft) => <EmailDialogInner app={props.app} title={draft.title} text={draft.text} />}
    </Show>
  );
}

function EmailDialogInner(props: { app: App; title: string; text: string }) {
  const app = props.app;
  const [to, setTo] = createSignal('');
  const [subject, setSubject] = createSignal(props.title || 'Note from Jotly');
  const [provider, setProvider] = createSignal<MailProvider>(app.mailProvider());
  const [busy, setBusy] = createSignal(false);
  const recipients = () => parseRecipients(to());
  const long = () => provider() === 'default' && props.text.length > MAILTO_LIMIT - 200;

  async function submit(e: Event) {
    e.preventDefault();
    const list = recipients();
    if (!list || busy()) return;
    setBusy(true);
    const ok = await app.sendNoteEmail({ provider: provider(), to: list, subject: subject(), text: props.text });
    setBusy(false);
    if (ok) app.closeEmailDialog();
  }

  return (
    <div
      class="dialog-overlay"
      onMouseDown={(e) => e.target === e.currentTarget && app.closeEmailDialog()}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.stopPropagation();
          app.closeEmailDialog();
        }
      }}
    >
      <form class="dialog email-dialog" role="dialog" aria-modal="true" aria-labelledby="email-title" onSubmit={submit}>
        <h2 id="email-title">Email this note</h2>
        <p>A new email opens with this note in it. Check it, then press Send there.</p>

        <label class="field-label" for="email-to">To</label>
        <input
          id="email-to"
          ref={(el) => setTimeout(() => el.focus(), 0)}
          class="input"
          type="text"
          inputmode="email"
          placeholder="name@example.com (you can also add it later)"
          value={to()}
          onInput={(e) => setTo(e.currentTarget.value)}
          aria-invalid={recipients() === null}
        />
        <Show when={recipients() === null}>
          <div class="field-error">Check the address. Separate several with commas.</div>
        </Show>

        <label class="field-label" for="email-subject">Subject</label>
        <input id="email-subject" class="input" type="text" value={subject()} onInput={(e) => setSubject(e.currentTarget.value)} />

        <div class="field-label">Send with</div>
        <div class="email-providers" role="radiogroup" aria-label="Send with">
          <For each={PROVIDERS}>
            {(p) => (
              <label class="email-provider" classList={{ active: provider() === p.id }} title={p.hint}>
                <input type="radio" name="mail-provider" checked={provider() === p.id} onChange={() => setProvider(p.id)} />
                <span>{p.label}</span>
              </label>
            )}
          </For>
        </div>
        <div class="field-hint">{PROVIDERS.find((p) => p.id === provider())?.hint}. Jotly remembers your choice.</div>
        <Show when={long()}>
          <div class="field-hint">This note is long: the email gets a shortened copy and the full text is copied for you to paste in. Gmail and Outlook.com fit more text.</div>
        </Show>

        <div class="dialog-actions">
          <button type="button" class="btn btn-ghost" onClick={() => app.closeEmailDialog()}>
            Cancel
          </button>
          <button type="submit" class="btn btn-primary" disabled={recipients() === null || busy()}>
            Create email
          </button>
        </div>
      </form>
    </div>
  );
}
