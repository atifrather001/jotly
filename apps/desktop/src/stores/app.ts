import { createEffect, createMemo, createSignal } from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import { call as invoke, errorMessage, isTauri } from '../lib/api';
import { markdownToHtml, parseMarkdownFile } from '../lib/markdown';
import { htmlToText } from '../lib/html';
import { buildComposeUrl, normalizeLinkHref, type MailProvider } from '../lib/mail';

export type View = 'home' | 'notes' | 'tasks' | 'search' | 'trash' | 'settings';

export interface Notebook {
  id: string;
  name: string;
  stack?: string;
  color?: string;
  updated: string;
  deleted_at?: string;
}

export interface Tag {
  id: string;
  name: string;
  parent_id?: string;
  color?: string;
  updated: string;
  deleted_at?: string;
}

export interface Note {
  id: string;
  notebook_id?: string;
  title: string;
  body_text: string;
  updated: string;
  created?: string;
  pinned: boolean;
  encrypted?: boolean;
  deleted_at?: string;
  /** Only from saves: the body after merging another computer's changes. */
  body_html?: string;
}

/** A notebook shared through a cloud-synced folder. */
export interface SharedNotebook {
  notebook_id: string;
  notebook_name: string;
  folder: string;
  linked_at: string;
  last_sync: string | null;
  last_error: string | null;
  notes: number;
  devices: { device_id: string; name: string; platform: string; last_seen: string; this_device: boolean }[];
}

export interface FoundSharedNotebook {
  folder: string;
  notebook_id: string;
  name: string;
  devices: string[];
  linked: boolean;
}

export interface SharedDiscovery {
  found: FoundSharedNotebook[];
  /** The cloud folders that were searched, with the reason when one couldn't be read. */
  searched: { name: string; path: string; error: string | null }[];
  /** The search stopped early because a cloud service was slow to list a folder. */
  incomplete?: boolean;
}

export interface SyncReport {
  changed_notes: string[];
  notebooks_changed: boolean;
  tags_changed: boolean;
  errors: string[];
}

export interface SavedSearch {
  id: string;
  name: string;
  query: string;
  updated: string;
}

export interface Attachment {
  id: string;
  note_id?: string;
  hash: string;
  mime: string;
  size: number;
  filename: string;
  ocr_status: string;
  ocr_text?: string;
  created: string;
}

export interface Task {
  id: string;
  note_id?: string;
  title: string;
  done: boolean;
  due_at?: string;
  remind_at?: string;
  repeat_rule?: string;
  priority: string;
  assignee?: string;
  created: string;
  updated: string;
}

export interface Template {
  id: string;
  name: string;
  body: string;
  variables: string[];
  builtin: boolean;
  updated: string;
}

export interface Share {
  id: string;
  token: string;
  target_type: string;
  target_id: string;
  expires_at?: string;
  password_protected: boolean;
  revoked: boolean;
  created: string;
}

export interface Grant {
  id: string;
  target_type: string;
  target_id: string;
  role: string;
  created: string;
}

export interface Comment {
  id: string;
  note_id: string;
  parent_id?: string;
  author: string;
  body: string;
  range_start?: number;
  range_end?: number;
  resolved: boolean;
  created: string;
}

export interface AiSettings {
  enabled: boolean;
  base_url: string;
  model: string;
  features: Record<string, boolean>;
  max_context_bytes: number;
}

export interface AiPrompt {
  system: string;
  user: string;
  feature: string;
  base_url: string;
  model: string;
}

export interface Presence {
  note_id: string;
  client_id: number;
  user_name: string;
  color: string;
  cursor: number;
}

export interface NoteVersion {
  id: string;
  note_id: string;
  snapshot_len: number;
  created: string;
  author?: string;
}

/** What the note list is currently showing. */
export type NoteFilter =
  | { kind: 'all' }
  | { kind: 'notebook'; id: string }
  | { kind: 'tag'; id: string }
  | { kind: 'pinned' }
  | { kind: 'search'; query: string; ids: string[] };

export type SortKey = 'updated' | 'created' | 'title';

export interface Toast {
  id: number;
  kind: 'info' | 'success' | 'error';
  text: string;
  action?: { label: string; run: () => void };
}

export interface AppInfo {
  name: string;
  version: string;
  tauri: string;
  webview: string;
  os: string;
  arch: string;
}

export interface CloudBackupConfig {
  folder: string | null;
  interval_minutes: number;
  include_markdown: boolean;
  last_run: string | null;
  last_error: string | null;
}

export interface LockStatus {
  locked: boolean;
  auto_lock_secs: number;
  has_passphrase: boolean;
  unlocked: boolean;
  app_lock: boolean;
}

export interface DialogRequest {
  kind: 'prompt' | 'confirm';
  title: string;
  message?: string;
  value?: string;
  placeholder?: string;
  confirmLabel?: string;
  danger?: boolean;
  password?: boolean;
  resolve: (v: string | boolean | null) => void;
}

export type Theme = 'dark' | 'light';

function useApp() {
  const [view, setView] = createSignal<View>('notes');
  const [notebooks, setNotebooks] = createStore<Notebook[]>([]);
  const [tags, setTags] = createStore<Tag[]>([]);
  const [notes, setNotes] = createStore<Note[]>([]);
  const [trashed, setTrashed] = createStore<Note[]>([]);
  const [noteTagPairs, setNoteTagPairs] = createSignal<{ note_id: string; tag_id: string }[]>([]);
  const [selectedNoteId, setSelectedNoteId] = createSignal<string | null>(null);
  const [loading, setLoading] = createSignal<boolean>(false);
  const [filter, setFilter] = createSignal<NoteFilter>({ kind: 'all' });
  const [sort, setSort] = createSignal<SortKey>((localStorage.getItem('jotly.sort') as SortKey) || 'updated');
  const [listQuery, setListQuery] = createSignal('');
  const [toasts, setToasts] = createSignal<Toast[]>([]);
  const [dialog, setDialog] = createSignal<DialogRequest | null>(null);
  const [aboutOpen, setAboutOpen] = createSignal(false);
  const openAbout = () => setAboutOpen(true);
  const closeAbout = () => setAboutOpen(false);
  async function appInfo(): Promise<AppInfo> {
    if (!isTauri()) return { name: 'Jotly', version: 'demo', tauri: '-', webview: '-', os: navigator.platform || 'Browser', arch: '' };
    return (await invoke('app_info')) as AppInfo;
  }
  async function openProjectUrl(url: string) {
    if (!isTauri()) { window.open(url, '_blank', 'noopener'); return; }
    try { await invoke('open_project_url', { url }); } catch (e) { fail('Could not open link', e); }
  }
  /** Open a web or mailto link outside Jotly (default browser / mail app). Returns false on failure. */
  async function openExternalUrl(url: string): Promise<boolean> {
    if (!isTauri()) { window.open(url, '_blank', 'noopener'); return true; }
    try { await invoke('open_external_url', { url }); return true; } catch (e) { fail('Could not open link', e); return false; }
  }
  /** Ctrl/Cmd-click on a link in a note: confirm, then open it in the default browser. */
  async function openNoteLink(href: string) {
    const url = normalizeLinkHref(href);
    if (!url) { toast("This link can't be opened from Jotly", 'error'); return; }
    const mail = url.toLowerCase().startsWith('mailto:');
    const ok = await confirmAction(mail ? 'Open in your mail app?' : 'Open link in your browser?', {
      message: mail
        ? `${url.slice(7)} will open in your email app, outside Jotly.`
        : `${url} will open in your web browser, outside Jotly. Only continue if you trust this site.`,
      confirmLabel: 'Open',
    });
    if (ok) await openExternalUrl(url);
  }
  // ── Email a note: a dialog asks for recipients and how to send, then a compose link opens. ──
  const [emailDraft, setEmailDraft] = createSignal<{ title: string; text: string } | null>(null);
  function openEmailDialog(title: string, text: string) {
    setEmailDraft({ title, text });
  }
  function closeEmailDialog() {
    setEmailDraft(null);
  }
  function mailProvider(): MailProvider {
    const v = localStorage.getItem('jotly.mailProvider');
    return v === 'gmail' || v === 'outlook' ? v : 'default';
  }
  /** Open a new email holding the note, in the chosen mail app. Returns true when it opened. */
  async function sendNoteEmail(opts: { provider: MailProvider; to: string[]; subject: string; text: string }) {
    localStorage.setItem('jotly.mailProvider', opts.provider);
    const { url, truncated } = buildComposeUrl(opts.provider, opts.to, opts.subject, opts.text);
    if (truncated) {
      try {
        await navigator.clipboard.writeText(opts.text);
      } catch (e) {
        fail('Could not copy the note to the clipboard', e);
        return false;
      }
    }
    if (!(await openExternalUrl(url))) return false;
    const where = opts.provider === 'gmail' ? 'Gmail' : opts.provider === 'outlook' ? 'Outlook' : 'your email app';
    toast(
      truncated
        ? `Opening ${where}. This note is long, so the email has a shortened copy. The full text is on your clipboard: paste it into the email.`
        : `Opening ${where}…`,
      truncated ? 'info' : 'success',
      truncated ? { label: 'OK', run: () => {} } : undefined,
    );
    return true;
  }
  async function thirdPartyLicenses(): Promise<string> {
    return isTauri() ? ((await invoke('third_party_licenses')) as string) : 'License list is available in the desktop app.';
  }
  const [theme, setThemeSig] = createSignal<Theme>((localStorage.getItem('jotly.theme') as Theme) || 'dark');
  const [saveState, setSaveState] = createSignal<'idle' | 'saving' | 'saved' | 'error'>('idle');

  // ── UI helpers: toasts + in-app dialogs (window.prompt/confirm do not work in Tauri) ──
  let toastSeq = 0;
  function toast(text: string, kind: Toast['kind'] = 'info', action?: Toast['action']) {
    const id = ++toastSeq;
    setToasts((t) => [...t, { id, kind, text, action }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), kind === 'error' ? 6000 : action ? 10000 : 3500);
  }
  function dismissToast(id: number) {
    setToasts((t) => t.filter((x) => x.id !== id));
  }
  function promptText(title: string, opts: { value?: string; placeholder?: string; message?: string; confirmLabel?: string; password?: boolean } = {}) {
    return new Promise<string | null>((resolve) =>
      setDialog({ kind: 'prompt', title, ...opts, resolve: (v) => { setDialog(null); resolve((v as string) ?? null); } }),
    );
  }
  function confirmAction(title: string, opts: { message?: string; confirmLabel?: string; danger?: boolean } = {}) {
    return new Promise<boolean>((resolve) =>
      setDialog({ kind: 'confirm', title, ...opts, resolve: (v) => { setDialog(null); resolve(!!v); } }),
    );
  }
  function fail(context: string, e: unknown) {
    console.error(context, e);
    toast(`${context}: ${errorMessage(e)}`, 'error');
  }

  function applyTheme(t: Theme) {
    const root = document.documentElement;
    root.classList.toggle('theme-light', t === 'light');
    root.style.colorScheme = t;
  }
  function setTheme(t: Theme) {
    setThemeSig(t);
    localStorage.setItem('jotly.theme', t);
    applyTheme(t);
  }
  applyTheme(theme());

  function setSortKey(k: SortKey) {
    setSort(k);
    localStorage.setItem('jotly.sort', k);
  }

  createEffect(() => {
    const id = selectedNoteId();
    if (id) localStorage.setItem('jotly.lastNote', id);
  });

  const selectedNote = () => notes.find((n) => n.id === selectedNoteId()) ?? null;

  const tagsByNote = createMemo(() => {
    const m = new Map<string, string[]>();
    for (const p of noteTagPairs()) {
      const arr = m.get(p.note_id);
      if (arr) arr.push(p.tag_id);
      else m.set(p.note_id, [p.tag_id]);
    }
    return m;
  });

  function noteTagIds(noteId: string): string[] {
    return tagsByNote().get(noteId) ?? [];
  }

  function countForNotebook(id: string) {
    return notes.filter((n) => n.notebook_id === id).length;
  }
  function countForTag(id: string) {
    let c = 0;
    for (const p of noteTagPairs()) if (p.tag_id === id && notes.some((n) => n.id === p.note_id)) c++;
    return c;
  }

  /** Notes for the middle column: filter → quick search → sort (pinned first). */
  const visibleNotes = createMemo(() => {
    const f = filter();
    let list = notes.slice();
    if (f.kind === 'notebook') list = list.filter((n) => n.notebook_id === f.id);
    else if (f.kind === 'tag') {
      const ids = new Set(noteTagPairs().filter((p) => p.tag_id === f.id).map((p) => p.note_id));
      list = list.filter((n) => ids.has(n.id));
    } else if (f.kind === 'pinned') list = list.filter((n) => n.pinned);
    else if (f.kind === 'search') {
      const ids = new Set(f.ids);
      list = list.filter((n) => ids.has(n.id));
    }
    const q = listQuery().trim().toLowerCase();
    if (q) {
      const words = q.split(/\s+/);
      list = list.filter((n) => {
        const hay = (n.title + ' ' + n.body_text).toLowerCase();
        return words.every((w) => hay.includes(w));
      });
    }
    const s = sort();
    list.sort((a, b) => {
      if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
      if (s === 'title') return (a.title || '').localeCompare(b.title || '', undefined, { sensitivity: 'base' });
      if (s === 'created') return (b.created ?? b.updated).localeCompare(a.created ?? a.updated);
      return b.updated.localeCompare(a.updated);
    });
    return list;
  });

  const filterTitle = createMemo(() => {
    const f = filter();
    if (f.kind === 'notebook') return notebooks.find((n) => n.id === f.id)?.name ?? 'Notebook';
    if (f.kind === 'tag') return '#' + (tags.find((t) => t.id === f.id)?.name ?? 'tag');
    if (f.kind === 'pinned') return 'Shortcuts';
    if (f.kind === 'search') return `Search: ${f.query}`;
    return 'All notes';
  });

  // ── Loaders ──
  async function loadNotebooks() {
    try {
      const list: Notebook[] = await invoke('list_notebooks');
      setNotebooks(reconcile(list.filter((n) => !n.deleted_at).sort((a, b) => a.name.localeCompare(b.name))));
    } catch (e) {
      fail('Could not load notebooks', e);
    }
  }

  async function loadTags() {
    try {
      const list: Tag[] = await invoke('list_tags');
      setTags(reconcile(list.filter((t) => !t.deleted_at).sort((a, b) => a.name.localeCompare(b.name))));
    } catch (e) {
      fail('Could not load tags', e);
    }
  }

  async function loadNoteTags() {
    try {
      setNoteTagPairs(await invoke('list_note_tag_pairs'));
    } catch (e) {
      console.error('loadNoteTags', e);
    }
  }

  async function loadNotes() {
    setLoading(true);
    try {
      const list: Note[] = await invoke('list_notes');
      setNotes(reconcile(list.filter((n) => !n.deleted_at), { key: 'id' }));
    } catch (e) {
      fail('Could not load notes', e);
    } finally {
      setLoading(false);
    }
  }

  async function loadTrash() {
    try {
      const list: Note[] = await invoke('list_trashed_notes');
      setTrashed(reconcile(list, { key: 'id' }));
    } catch (e) {
      fail('Could not load trash', e);
    }
  }

  async function loadAll() {
    await Promise.all([loadNotebooks(), loadTags(), loadNotes(), loadNoteTags(), loadSavedSearches()]);
    if (isTauri() && localStorage.getItem('jotly.tagCleanup.v1') !== 'done') {
      // Earlier versions left a tag behind after it was removed from its last note.
      await pruneUnusedTags(tags.map((t) => t.id));
      localStorage.setItem('jotly.tagCleanup.v1', 'done');
    }
    if (!selectedNoteId() || !notes.some((n) => n.id === selectedNoteId())) {
      const last = localStorage.getItem('jotly.lastNote');
      const pick = notes.find((n) => n.id === last) ?? visibleNotes()[0];
      if (pick) setSelectedNoteId(pick.id);
    }
  }

  // ── Notebooks ──
  async function createNotebook(name: string, stack?: string) {
    try {
      const nb: Notebook = await invoke('create_notebook', { name, stack: stack ?? null, color: null });
      setNotebooks((prev) => [...prev, nb].sort((a, b) => a.name.localeCompare(b.name)));
      return nb;
    } catch (e) {
      fail('Could not create notebook', e);
      throw e;
    }
  }
  async function renameNotebook(id: string, name: string) {
    const nb = notebooks.find((n) => n.id === id);
    if (!nb) return;
    try {
      const updated: Notebook = await invoke('update_notebook', { id, name, stack: nb.stack ?? null, color: nb.color ?? null });
      setNotebooks((prev) => prev.map((n) => (n.id === id ? updated : n)).sort((a, b) => a.name.localeCompare(b.name)));
    } catch (e) {
      fail('Could not rename notebook', e);
    }
  }
  /** Deleting a notebook moves its notes to the trash (like Evernote). */
  async function deleteNotebook(id: string) {
    try {
      // A shared notebook stops syncing here first, so deleting it on this
      // computer doesn't put its notes in the trash on the other computers.
      if (sharedInfo(id)) await stopSharing(id);
      for (const n of notes.filter((x) => x.notebook_id === id)) await invoke('soft_delete_note', { id: n.id });
      await invoke('delete_notebook', { id });
      setNotebooks((prev) => prev.filter((n) => n.id !== id));
      const f = filter();
      if (f.kind === 'notebook' && f.id === id) setFilter({ kind: 'all' });
      await loadNotes();
      toast('Notebook deleted. Its notes are in the trash.', 'success');
    } catch (e) {
      fail('Could not delete notebook', e);
    }
  }

  // ── Tags ──
  async function createTag(name: string) {
    const existing = tags.find((t) => t.name.toLowerCase() === name.toLowerCase());
    if (existing) return existing;
    try {
      const t: Tag = await invoke('create_tag', { name, parentId: null, color: null });
      setTags((prev) => [...prev, t].sort((a, b) => a.name.localeCompare(b.name)));
      return t;
    } catch (e) {
      fail('Could not create tag', e);
      throw e;
    }
  }
  async function renameTag(id: string, name: string) {
    const t = tags.find((x) => x.id === id);
    if (!t) return;
    try {
      const u: Tag = await invoke('update_tag', { id, name, parentId: t.parent_id ?? null, color: t.color ?? null });
      setTags((prev) => prev.map((x) => (x.id === id ? u : x)).sort((a, b) => a.name.localeCompare(b.name)));
    } catch (e) {
      fail('Could not rename tag', e);
    }
  }
  async function deleteTag(id: string) {
    try {
      // Detach from notes first so no dangling chips remain.
      for (const noteId of new Set(noteTagPairs().filter((p) => p.tag_id === id).map((p) => p.note_id))) {
        await invoke('set_note_tags', { noteId, tagIds: noteTagIds(noteId).filter((t) => t !== id) });
      }
      await invoke('delete_tag', { id });
      setTags((prev) => prev.filter((t) => t.id !== id));
      setNoteTagPairs((prev) => prev.filter((p) => p.tag_id !== id));
      const f = filter();
      if (f.kind === 'tag' && f.id === id) setFilter({ kind: 'all' });
    } catch (e) {
      fail('Could not delete tag', e);
    }
  }

  // ── Notes ──
  let focusTitleId: string | null = null;
  /** True once for a freshly created note, so the editor focuses its title. */
  function consumeFocusTitle(id: string) {
    if (focusTitleId !== id) return false;
    focusTitleId = null;
    return true;
  }

  async function createNote(title: string, body: string, notebook_id?: string, bodyHtml?: string) {
    try {
      const f = filter();
      const nb = notebook_id ?? (f.kind === 'notebook' ? f.id : undefined);
      const note: Note = await invoke('create_note', { title, body, notebookId: nb ?? null, bodyHtml: bodyHtml ?? null });
      setNotes((prev) => [note, ...prev]);
      if (f.kind === 'tag') {
        await setNoteTags(note.id, [f.id]);
      } else if (f.kind === 'search' || f.kind === 'pinned') {
        setFilter({ kind: 'all' });
      }
      setListQuery('');
      // Move keyboard focus into the new note's title (not the button that created it).
      (document.activeElement as HTMLElement | null)?.blur?.();
      focusTitleId = note.id;
      setSelectedNoteId(note.id);
      setView('notes');
      return note;
    } catch (e) {
      fail('Could not create note', e);
      throw e;
    }
  }

  async function updateNote(
    id: string, title: string, body: string, notebook_id?: string, pinned?: boolean, bodyHtml?: string,
    baseHtml?: string | null, baseTitle?: string | null,
  ) {
    try {
      const note: Note = await invoke('update_note', {
        id, title, body, notebookId: notebook_id ?? null, pinned: pinned ?? null, bodyHtml: bodyHtml ?? null,
        baseHtml: baseHtml ?? null, baseTitle: baseTitle ?? null,
      });
      const { body_html: _merged, ...plain } = note;
      setNotes((prev) => prev.map((n) => (n.id === id ? plain : n)));
      return note;
    } catch (e) {
      console.error('updateNote', e);
      throw e;
    }
  }

  /** Rich-text content (sanitized HTML) for the editor. */
  async function getNoteContent(id: string) {
    return (await invoke('get_note_content', { id })) as { id: string; html: string; encrypted: boolean };
  }

  /** Persist title + rich body from the editor. */
  /** `baseHtml`/`baseTitle`: what the editor started from, so the backend can
   *  merge a change that arrived from another computer in the meantime. */
  async function saveNoteContent(id: string, title: string, html: string, text: string, baseHtml?: string | null, baseTitle?: string | null) {
    const n = notes.find((x) => x.id === id);
    if (!n) return;
    setSaveState('saving');
    try {
      const saved = await updateNote(id, title, text, n.notebook_id, n.pinned, html, baseHtml, baseTitle);
      setSaveState('saved');
      return saved;
    } catch (e) {
      setSaveState('error');
      fail('Could not save note', e);
    }
  }

  async function deleteNote(id: string) {
    try {
      const idx = visibleNotes().findIndex((n) => n.id === id);
      await invoke('soft_delete_note', { id });
      setNotes((prev) => prev.filter((n) => n.id !== id));
      if (selectedNoteId() === id) {
        const list = visibleNotes();
        setSelectedNoteId(list[Math.min(idx, list.length - 1)]?.id ?? null);
      }
      toast('Moved to trash', 'success', {
        label: 'Undo',
        run: () => void restoreNote(id).then(() => setSelectedNoteId(id)).catch(() => {}),
      });
    } catch (e) {
      fail('Could not delete note', e);
      throw e;
    }
  }

  /** Move several notes to the trash at once, with one Undo. */
  async function trashNotes(ids: string[]) {
    const done: string[] = [];
    for (const id of ids) {
      try {
        await invoke('soft_delete_note', { id });
        done.push(id);
      } catch (e) {
        fail('Could not delete note', e);
      }
    }
    const gone = new Set(done);
    setNotes((prev) => prev.filter((n) => !gone.has(n.id)));
    if (selectedNoteId() && gone.has(selectedNoteId()!)) setSelectedNoteId(visibleNotes()[0]?.id ?? null);
    if (done.length) {
      toast(`Moved ${done.length} note${done.length === 1 ? '' : 's'} to trash`, 'success', {
        label: 'Undo',
        run: () => void (async () => {
          for (const id of done) await invoke('restore_note', { id }).catch(() => {});
          await loadNotes();
          setTrashed((prev) => prev.filter((n) => !gone.has(n.id)));
          toast('Notes restored', 'success');
        })(),
      });
    }
  }

  async function restoreNote(id: string) {
    try {
      await invoke('restore_note', { id });
      setTrashed((prev) => prev.filter((n) => n.id !== id));
      await loadNotes();
      toast('Note restored', 'success');
    } catch (e) {
      fail('Could not restore note', e);
      throw e;
    }
  }

  async function purgeNote(id: string) {
    try {
      const tagIds = noteTagIds(id);
      await invoke('purge_note', { id });
      setTrashed((prev) => prev.filter((n) => n.id !== id));
      setNoteTagPairs((prev) => prev.filter((p) => p.note_id !== id));
      await pruneUnusedTags(tagIds);
    } catch (e) {
      fail('Could not delete note', e);
    }
  }

  async function emptyTrash() {
    try {
      const ids = new Set(trashed.map((t) => t.id));
      const tagIds = noteTagPairs().filter((p) => ids.has(p.note_id)).map((p) => p.tag_id);
      const n: number = await invoke('empty_trash');
      setTrashed([]);
      setNoteTagPairs((prev) => prev.filter((p) => !ids.has(p.note_id)));
      await pruneUnusedTags(tagIds);
      toast(`Permanently deleted ${n} note${n === 1 ? '' : 's'}`, 'success');
    } catch (e) {
      fail('Could not empty trash', e);
    }
  }

  async function moveNote(id: string, notebook_id?: string) {
    try {
      const note: Note = await invoke('move_note', { id, notebookId: notebook_id ?? null });
      setNotes((prev) => prev.map((n) => (n.id === id ? note : n)));
      return note;
    } catch (e) {
      fail('Could not move note', e);
      throw e;
    }
  }

  async function duplicateNote(id: string) {
    const n = notes.find((x) => x.id === id);
    if (!n) return;
    try {
      const c = await getNoteContent(id);
      const copy = await createNote(`${n.title || 'Untitled'} (copy)`, n.body_text, n.notebook_id, c.html);
      const tagIds = noteTagIds(id);
      if (tagIds.length) await setNoteTags(copy.id, tagIds);
      toast('Note duplicated', 'success');
    } catch (e) {
      fail('Could not duplicate note', e);
    }
  }

  /**
   * Delete tags that no note (including notes in the trash) uses any more.
   * Only the given candidates are checked, so a tag just created from the
   * sidebar for later use is kept.
   */
  async function pruneUnusedTags(candidates: Iterable<string>) {
    const used = new Set(noteTagPairs().map((p) => p.tag_id));
    const gone = [...new Set(candidates)].filter((id) => !used.has(id) && tags.some((t) => t.id === id));
    for (const id of gone) {
      try {
        await invoke('delete_tag', { id });
      } catch (e) {
        console.error('prune tag', e);
        continue;
      }
      setTags((prev) => prev.filter((t) => t.id !== id));
      const f = filter();
      if (f.kind === 'tag' && f.id === id) setFilter({ kind: 'all' });
    }
  }

  async function setNoteTags(note_id: string, tag_ids: string[]) {
    try {
      const before = noteTagIds(note_id);
      await invoke('set_note_tags', { noteId: note_id, tagIds: tag_ids });
      setNoteTagPairs((prev) => [
        ...prev.filter((p) => p.note_id !== note_id),
        ...tag_ids.map((tag_id) => ({ note_id, tag_id })),
      ]);
      // A tag removed from its last note disappears from the sidebar too.
      const removed = before.filter((t) => !tag_ids.includes(t));
      if (removed.length) await pruneUnusedTags(removed);
    } catch (e) {
      fail('Could not update tags', e);
      throw e;
    }
  }

  async function setPinned(id: string, pinned: boolean, quiet = false) {
    const n = notes.find((x) => x.id === id);
    if (!n) return;
    try {
      // pinned-only update: body_html omitted → backend keeps rich body untouched
      const c = await getNoteContent(id);
      await updateNote(id, n.title, n.body_text, n.notebook_id, pinned, c.html || undefined);
      if (!quiet) toast(pinned ? 'Added to shortcuts' : 'Removed from shortcuts', 'success');
    } catch (e) {
      fail('Could not update shortcut', e);
      throw e;
    }
  }

  // ── Search ──
  async function searchNotes(query: string) {
    try {
      const hits: { id: string; title: string; score: number }[] = await invoke('search_notes', { query });
      return hits;
    } catch (e) {
      console.error('searchNotes', e);
      return [];
    }
  }

  /// Structured search using the filters UI / command palette.
  async function searchWithFilters(filters: { text?: string; notebook_id?: string; tag_ids?: string[] }) {
    try {
      const res: { hits: { id: string; title: string; score: number }[]; query: string; total: number } =
        await invoke('search_with_filters', { filters });
      return res;
    } catch (e) {
      console.error('searchWithFilters', e);
      return { hits: [], query: '', total: 0 };
    }
  }

  /** Run a full query (search syntax) and show results in the note list. */
  async function runSearch(query: string) {
    const q = query.trim();
    if (!q) {
      setFilter({ kind: 'all' });
      return;
    }
    const res = await searchWithFilters({ text: q });
    setFilter({ kind: 'search', query: q, ids: res.hits.map((h) => h.id) });
    setListQuery('');
    setView('notes');
    setSelectedNoteId(res.hits[0]?.id ?? null);
  }

  // ── Saved searches ──
  const [savedSearches, setSavedSearches] = createStore<SavedSearch[]>([]);

  async function loadSavedSearches() {
    try {
      const list: SavedSearch[] = await invoke('list_saved_searches');
      setSavedSearches(reconcile(list));
    } catch (e) {
      console.error('loadSavedSearches', e);
    }
  }

  async function createSavedSearch(name: string, query: string) {
    try {
      const s: SavedSearch = await invoke('create_saved_search', { name, query });
      setSavedSearches((prev) => [...prev, s]);
      return s;
    } catch (e) {
      fail('Could not save search', e);
      throw e;
    }
  }

  async function deleteSavedSearch(id: string) {
    try {
      await invoke('delete_saved_search', { id });
      setSavedSearches((prev) => prev.filter((s) => s.id !== id));
    } catch (e) {
      fail('Could not delete saved search', e);
      throw e;
    }
  }

  // ── Attachments / OCR ──
  async function listAttachments(noteId: string) {
    const list: Attachment[] = await invoke('list_attachments', { noteId });
    return list;
  }

  async function addAttachment(noteId: string, filename: string, mime: string, bytes: number[]) {
    const dto: Attachment = await invoke('add_attachment', { noteId, filename, mime, bytes });
    return dto;
  }

  async function extractPdfText(attachmentId: string) {
    return (await invoke('extract_pdf_text_cmd', { attachmentId })) as string;
  }

  async function runPendingOcr() {
    return (await invoke('run_pending_ocr')) as Attachment[];
  }

  async function searchAttachmentText(query: string) {
    return (await invoke('search_attachment_text', { query })) as Attachment[];
  }

  // ── Tasks / reminders ──
  async function listTasksBucket(bucket: string) {
    return (await invoke('list_tasks_bucket', { bucket })) as Task[];
  }

  async function listTasks() {
    return (await invoke('list_tasks')) as Task[];
  }

  async function createTask(title: string, due_at?: string, priority?: string, repeat_rule?: string, note_id?: string) {
    return (await invoke('create_task', {
      title, noteId: note_id ?? null, dueAt: due_at ?? null, priority: priority ?? null, repeatRule: repeat_rule ?? null,
    })) as Task;
  }

  async function toggleTask(id: string, done: boolean) {
    await invoke('toggle_task', { id, done });
  }

  async function deleteTask(id: string) {
    await invoke('delete_task', { id });
  }

  async function createReminder(targetId: string, targetType: string, fireAt: string) {
    return await invoke('create_reminder', { targetId, targetType, fireAt });
  }

  async function dueReminders() {
    return (await invoke('due_reminders')) as { id: string; target_type: string; target_id: string; fire_at: string }[];
  }

  // ── Templates ──
  const [templates, setTemplates] = createStore<Template[]>([]);

  async function loadTemplates() {
    try {
      const list: Template[] = await invoke('list_templates');
      setTemplates(reconcile(list));
    } catch (e) {
      console.error('loadTemplates', e);
    }
  }

  async function createNoteFromTemplate(template: Template) {
    const rendered: string = await invoke('render_template', { templateId: template.id, title: template.name, body: template.body });
    const titleMatch = rendered.match(/^#\s+(.+)$/m);
    const title = titleMatch ? titleMatch[1].trim() : template.name;
    const bodyMd = rendered.replace(/^#\s+.+\n+/, '');
    const html = markdownToHtml(bodyMd);
    return await createNote(title, htmlToText(html), undefined, html);
  }

  async function deleteTemplate(id: string) {
    await invoke('delete_template', { id });
    setTemplates((prev) => prev.filter((t) => t.id !== id));
  }
  const [templatePickerOpen, setTemplatePickerOpen] = createSignal(false);
  function openTemplatePicker() {
    void loadTemplates();
    setTemplatePickerOpen(true);
  }

  async function saveNoteAsTemplate(noteId: string, name: string) {
    return (await invoke('save_note_as_template', { noteId, name })) as Template;
  }

  async function syncNoteLinks(noteId: string) {
    return (await invoke('sync_note_links', { noteId })) as string[];
  }

  async function getBacklinks(noteId: string) {
    try {
      return (await invoke('get_note_backlinks', { noteId })) as Note[];
    } catch {
      return [];
    }
  }

  // ── Version history ──
  async function listNoteVersions(noteId: string) {
    return (await invoke('list_note_versions', { noteId })) as NoteVersion[];
  }
  async function snapshotNote(noteId: string) {
    return await invoke('snapshot_note', { noteId, author: null });
  }
  async function restoreNoteVersion(versionId: string) {
    await invoke('restore_note_version', { versionId });
    await loadNotes();
  }

  // ── Import / export / backup ──
  async function importEnex(xml: string, notebookName?: string) {
    const r = (await invoke('import_enex_cmd', { xml, notebookName: notebookName ?? null })) as {
      notes: number; tags: number; attachments: number; warnings: string[];
    };
    await loadAll();
    return r;
  }
  /** Import .md/.txt files. Each file becomes a note; front matter and #hashtags become tags. */
  async function importMarkdownFiles(files: { name: string; text: string; folder?: string }[], defaultNotebook = 'Imported Markdown') {
    const nbCache = new Map<string, string>();
    async function notebookId(name: string) {
      const key = name.toLowerCase();
      if (nbCache.has(key)) return nbCache.get(key)!;
      const existing = notebooks.find((n) => n.name.toLowerCase() === key);
      const id = existing ? existing.id : ((await invoke('create_notebook', { name, stack: null, color: null })) as Notebook).id;
      nbCache.set(key, id);
      return id;
    }
    const tagCache = new Map<string, string>(tags.map((t) => [t.name.toLowerCase(), t.id]));
    async function tagId(name: string) {
      const key = name.toLowerCase();
      if (tagCache.has(key)) return tagCache.get(key)!;
      const t = (await invoke('create_tag', { name, parentId: null, color: null })) as Tag;
      tagCache.set(key, t.id);
      return t.id;
    }
    let imported = 0;
    const failed: string[] = [];
    for (const f of files) {
      try {
        const parsed = parseMarkdownFile(f.text, f.name);
        const nb = await notebookId(f.folder || defaultNotebook);
        const note = (await invoke('create_note', { title: parsed.title, body: parsed.text, notebookId: nb, bodyHtml: parsed.html })) as Note;
        if (parsed.tags.length) {
          const ids = [] as string[];
          for (const t of parsed.tags) ids.push(await tagId(t));
          await invoke('set_note_tags', { noteId: note.id, tagIds: ids });
        }
        imported++;
      } catch (e) {
        failed.push(`${f.name}: ${errorMessage(e)}`);
      }
    }
    await loadAll();
    return { imported, failed };
  }
  // ── Shared notebooks (live sync through a cloud-synced folder) ──
  const [sharedNotebooks, setSharedNotebooks] = createSignal<SharedNotebook[]>([]);
  const [remoteChange, setRemoteChange] = createSignal<{ ids: string[]; seq: number }>({ ids: [], seq: 0 });
  const [sharedDialog, setSharedDialog] = createSignal<null | { mode: 'share'; notebookId: string } | { mode: 'open' }>(null);
  async function loadSharedNotebooks() {
    if (!isTauri()) return;
    try {
      setSharedNotebooks((await invoke('folder_sync_status')) as SharedNotebook[]);
    } catch (e) {
      console.error('folder_sync_status', e);
    }
  }
  const sharedInfo = (notebookId: string | undefined) => (notebookId ? sharedNotebooks().find((s) => s.notebook_id === notebookId) : undefined);
  async function shareNotebook(notebookId: string, folder: string) {
    const r = (await invoke('folder_sync_share', { notebookId, folder })) as { notebook_id: string; name: string; folder: string };
    await loadSharedNotebooks();
    return r;
  }
  async function openSharedNotebook(folder: string) {
    const r = (await invoke('folder_sync_open', { folder })) as { notebook_id: string; name: string; folder: string };
    await loadAll();
    await loadSharedNotebooks();
    openFilter({ kind: 'notebook', id: r.notebook_id });
    return r;
  }
  async function stopSharing(notebookId: string) {
    await invoke('folder_sync_stop', { notebookId });
    await loadSharedNotebooks();
  }
  async function discoverSharedNotebooks(extra?: string) {
    return (await invoke('folder_sync_discover', { extra: extra ?? null })) as SharedDiscovery;
  }
  async function syncNow() {
    const r = (await invoke('folder_sync_now')) as SyncReport;
    await loadSharedNotebooks();
    return r;
  }
  async function onRemoteSync(r: SyncReport) {
    await Promise.all([
      r.notebooks_changed ? loadNotebooks() : Promise.resolve(),
      r.tags_changed ? loadTags() : Promise.resolve(),
      r.changed_notes.length ? reloadNotesQuietly() : Promise.resolve(),
      r.changed_notes.length || r.tags_changed ? loadNoteTags() : Promise.resolve(),
    ]);
    if (r.changed_notes.length && view() === 'trash') await loadTrash();
    setRemoteChange((p) => ({ ids: r.changed_notes, seq: p.seq + 1 }));
    void loadSharedNotebooks();
  }
  /** Like loadNotes, without the loading state (the list must not flicker). */
  async function reloadNotesQuietly() {
    try {
      const list: Note[] = await invoke('list_notes');
      setNotes(reconcile(list.filter((n) => !n.deleted_at), { key: 'id' }));
    } catch (e) {
      console.error('reloadNotes', e);
    }
  }
  if (isTauri()) {
    void import('@tauri-apps/api/event').then(({ listen }) =>
      listen<SyncReport>('folder-sync://changed', (e) => void onRemoteSync(e.payload)),
    );
    // A note arrived from Claude or the web clipper.
    void import('@tauri-apps/api/event').then(({ listen }) =>
      listen('notes-changed', () => {
        void Promise.all([loadNotebooks(), loadTags(), loadNoteTags(), reloadNotesQuietly()]);
      }),
    );
    void loadSharedNotebooks();
    window.setInterval(() => void loadSharedNotebooks(), 20_000);
  }

  // ── Cloud folder backup ──
  async function getCloudBackup() {
    return (await invoke('get_cloud_backup')) as CloudBackupConfig;
  }
  async function setCloudBackup(folder: string | null, intervalMinutes: number, includeMarkdown: boolean) {
    return (await invoke('set_cloud_backup', { folder, intervalMinutes, includeMarkdown })) as CloudBackupConfig;
  }
  async function cloudBackupStatus() {
    return (await invoke('cloud_backup_status')) as { newer_from: { device_name: string; at: string } | null; this_device: string };
  }
  async function runCloudBackup(force = false) {
    return (await invoke('run_cloud_backup', { force })) as { path: string; notes: number; markdown_files: number; at: string };
  }
  async function detectCloudFolders() {
    return (await invoke('detect_cloud_folders')) as { name: string; path: string }[];
  }
  async function listCloudSnapshots() {
    return (await invoke('list_cloud_snapshots')) as { path: string; modified: string; size: number }[];
  }
  async function restoreCloudSnapshot(path: string) {
    await invoke('restore_cloud_snapshot', { path });
    setSelectedNoteId(null);
    await loadAll();
  }

  async function exportNote(noteId: string, format: 'md' | 'html' | 'enex' | 'pdf' | 'txt') {
    return (await invoke('export_note_cmd', { noteId, format })) as string;
  }
  async function exportLibrary(format: 'json' | 'enex') {
    return (await invoke('export_library_cmd', { format })) as string;
  }
  async function exportNoteMarkdown(noteId: string, outputDir: string) {
    return (await invoke('export_note_markdown_cmd', { noteId, outputDir })) as string;
  }
  async function exportJsonBackup(outputPath: string) {
    return (await invoke('export_json_backup_cmd', { outputPath })) as string;
  }
  async function createBackup() {
    return (await invoke('create_backup_cmd')) as { path: string; created_at: string; size: number };
  }
  async function listBackups() {
    return (await invoke('list_backups_cmd')) as { path: string; created_at: string; size: number }[];
  }
  async function logicalDbHash() {
    return (await invoke('logical_db_hash')) as string;
  }

  // ── Security / encryption ──
  const [lockStatus, setLockStatus] = createSignal<LockStatus>({ locked: false, auto_lock_secs: 0, has_passphrase: false, unlocked: false, app_lock: false });
  const locked = () => lockStatus().locked;
  const setLocked = (v: boolean) => setLockStatus((s) => ({ ...s, locked: v }));
  async function lockCall(cmd: string, args?: Record<string, unknown>) {
    const s = (await invoke(cmd, args)) as LockStatus;
    setLockStatus(s);
    return s;
  }
  const refreshLockStatus = () => lockCall('is_locked');
  const unlockLibrary = (passphrase: string) => lockCall('unlock_library', { passphrase });
  const lockLibrary = () => lockCall('lock_library');
  const checkAutoLock = () => lockCall('check_auto_lock');
  const setAppLock = (enabled: boolean) => lockCall('set_app_lock', { enabled });
  async function setAutoLock(secs: number) {
    await invoke('set_auto_lock', { secs });
    await refreshLockStatus();
  }

  /** Make sure the session key is available, prompting for (or setting) the passphrase. */
  async function ensureUnlocked(): Promise<boolean> {
    const st = await refreshLockStatus().catch(() => lockStatus());
    if (st.unlocked) return true;
    const first = !st.has_passphrase;
    for (;;) {
      const p = await promptText(first ? 'Set a library passphrase' : 'Enter your passphrase', {
        password: true,
        placeholder: 'Passphrase',
        confirmLabel: first ? 'Set passphrase' : 'Unlock',
        message: first
          ? 'Encrypted notes are protected with this passphrase (at least 6 characters). It cannot be recovered if you forget it.'
          : 'Your library passphrase is needed to encrypt or open protected notes.',
      });
      if (p == null) return false;
      try {
        await unlockLibrary(p);
        if (first) toast('Passphrase set', 'success');
        return true;
      } catch (e) {
        toast(errorMessage(e), 'error');
      }
    }
  }

  async function touchActivity() {
    try {
      await invoke('touch_activity');
    } catch {
      /* ignore */
    }
  }

  async function encryptNote(noteId: string) {
    await invoke('encrypt_note_cmd', { noteId });
    await loadNotes();
  }

  async function decryptNote(noteId: string) {
    const plaintext = (await invoke('decrypt_note_cmd', { noteId })) as string;
    await loadNotes();
    return plaintext;
  }

  // ── Sharing / comments / presence ──
  const [comments, setComments] = createStore<Comment[]>([]);
  const [presence, setPresence] = createSignal<Presence[]>([]);

  async function createShare(targetType: string, targetId: string, password?: string, expiresInSecs?: number) {
    return (await invoke('create_share_cmd', { targetType, targetId, password: password ?? null, expiresInSecs: expiresInSecs ?? null })) as Share;
  }
  async function listShares(targetId: string) {
    return (await invoke('list_shares_cmd', { targetId })) as Share[];
  }
  async function revokeShare(shareId: string) {
    await invoke('revoke_share_cmd', { shareId });
  }
  async function grantAccess(targetType: string, targetId: string, granteeEmail: string, role: string) {
    return (await invoke('grant_access_cmd', { targetType, targetId, granteeId: null, granteeEmail, role })) as Grant;
  }
  async function sharedWithMe(granteeId: string) {
    return (await invoke('shared_with_me_cmd', { granteeId })) as Grant[];
  }

  async function loadComments(noteId: string) {
    try {
      const list: Comment[] = await invoke('list_comments_cmd', { noteId });
      setComments(reconcile(list));
    } catch (e) {
      console.error('loadComments', e);
    }
  }
  async function addComment(noteId: string, author: string, body: string, rangeStart?: number, rangeEnd?: number) {
    const c: Comment = await invoke('add_comment_cmd', {
      noteId, author, body, parentId: null, rangeStart: rangeStart ?? null, rangeEnd: rangeEnd ?? null,
    });
    setComments((prev) => [...prev, c]);
    return c;
  }
  async function resolveComment(commentId: string, resolved: boolean) {
    await invoke('resolve_comment_cmd', { commentId, resolved });
    setComments((prev) => prev.map((c) => (c.id === commentId ? { ...c, resolved } : c)));
  }

  async function broadcastPresence(noteId: string, clientId: number, userName: string, color: string, cursor: number) {
    try {
      await invoke('set_presence_cmd', { noteId, clientId, userName, color, cursor });
    } catch {
      /* presence is best-effort */
    }
  }
  async function loadPresence(noteId: string) {
    try {
      const list: Presence[] = await invoke('get_presence_cmd', { noteId });
      setPresence(list);
    } catch {
      /* ignore */
    }
  }

  // ── Optional AI assistant ──
  async function aiGetSettings() {
    return (await invoke('ai_get_settings')) as AiSettings;
  }
  async function aiSetSettings(settings: AiSettings) {
    await invoke('ai_set_settings', { settings });
  }
  async function aiBuildPrompt(feature: string, noteId: string) {
    return (await invoke('ai_build_prompt', { feature, noteId })) as AiPrompt;
  }
  async function aiApplyTags(noteId: string, response: string) {
    const r = (await invoke('ai_apply_tags', { noteId, response })) as string[];
    await Promise.all([loadTags(), loadNoteTags()]);
    return r;
  }
  async function aiApplyActionItems(noteId: string, response: string) {
    return (await invoke('ai_apply_action_items', { noteId, response })) as string[];
  }

  /** Open a notebook / tag / shortcut / all notes in the list. */
  function openFilter(f: NoteFilter) {
    setFilter(f);
    setListQuery('');
    setView('notes');
    // keep the current note if it is still visible, else select the first
    queueMicrotask(() => {
      const list = visibleNotes();
      if (!list.some((n) => n.id === selectedNoteId())) setSelectedNoteId(list[0]?.id ?? null);
    });
  }

  function openNote(id: string) {
    const n = notes.find((x) => x.id === id);
    if (!n) return;
    if (!visibleNotes().some((x) => x.id === id)) setFilter({ kind: 'all' });
    setListQuery('');
    setView('notes');
    setSelectedNoteId(id);
  }

  return {
    view,
    setView,
    // Store-backed collections are exposed as accessors so components can call
    // app.notes() / app.notebooks() reactively.
    notebooks: () => notebooks,
    setNotebooks,
    tags: () => tags,
    setTags,
    notes: () => notes,
    setNotes,
    trashed: () => trashed,
    visibleNotes,
    filter,
    setFilter,
    filterTitle,
    openFilter,
    openNote,
    sort,
    setSort: setSortKey,
    listQuery,
    setListQuery,
    noteTagIds,
    countForNotebook,
    countForTag,
    selectedNoteId,
    setSelectedNoteId,
    selectedNote,
    loading,
    setLoading,
    saveState,
    setSaveState,
    loadAll,
    loadNotebooks,
    loadTags,
    loadNoteTags,
    loadNotes,
    loadTrash,
    createNotebook,
    renameNotebook,
    deleteNotebook,
    createTag,
    renameTag,
    deleteTag,
    createNote,
    updateNote,
    getNoteContent,
    saveNoteContent,
    deleteNote,
    restoreNote,
    purgeNote,
    emptyTrash,
    moveNote,
    duplicateNote,
    setPinned,
    setNoteTags,
    searchNotes,
    searchWithFilters,
    runSearch,
    savedSearches: () => savedSearches,
    setSavedSearches,
    loadSavedSearches,
    createSavedSearch,
    deleteSavedSearch,
    listAttachments,
    addAttachment,
    extractPdfText,
    runPendingOcr,
    searchAttachmentText,
    listTasks,
    listTasksBucket,
    createTask,
    toggleTask,
    deleteTask,
    createReminder,
    dueReminders,
    templates: () => templates,
    setTemplates,
    loadTemplates,
    createNoteFromTemplate,
    saveNoteAsTemplate,
    deleteTemplate,
    templatePickerOpen,
    setTemplatePickerOpen,
    openTemplatePicker,
    syncNoteLinks,
    getBacklinks,
    listNoteVersions,
    snapshotNote,
    restoreNoteVersion,
    importEnex,
    exportNote,
    exportLibrary,
    exportNoteMarkdown,
    exportJsonBackup,
    createBackup,
    listBackups,
    logicalDbHash,
    locked,
    setLocked,
    refreshLockStatus,
    unlockLibrary,
    lockLibrary,
    touchActivity,
    checkAutoLock,
    lockStatus,
    setAppLock,
    setAutoLock,
    ensureUnlocked,
    consumeFocusTitle,
    importMarkdownFiles,
    trashNotes,
    aboutOpen,
    openAbout,
    closeAbout,
    appInfo,
    openProjectUrl,
    openExternalUrl,
    openNoteLink,
    emailDraft,
    openEmailDialog,
    closeEmailDialog,
    mailProvider,
    sendNoteEmail,
    thirdPartyLicenses,
    getCloudBackup,
    setCloudBackup,
    runCloudBackup,
    cloudBackupStatus,
    detectCloudFolders,
    listCloudSnapshots,
    restoreCloudSnapshot,
    sharedNotebooks,
    loadSharedNotebooks,
    sharedInfo,
    shareNotebook,
    openSharedNotebook,
    stopSharing,
    discoverSharedNotebooks,
    syncNow,
    remoteChange,
    sharedDialog,
    setSharedDialog,
    encryptNote,
    decryptNote,
    createShare,
    listShares,
    revokeShare,
    grantAccess,
    sharedWithMe,
    comments: () => comments,
    setComments,
    loadComments,
    addComment,
    resolveComment,
    presence,
    setPresence: broadcastPresence,
    loadPresence,
    aiGetSettings,
    aiSetSettings,
    aiBuildPrompt,
    aiApplyTags,
    aiApplyActionItems,
    // UI
    toast,
    toasts,
    dismissToast,
    dialog,
    promptText,
    confirmAction,
    fail,
    theme,
    setTheme,
  };
}

export type App = ReturnType<typeof useApp>;
export { useApp };
