import { createEffect, createMemo, createResource, createSignal, For, Match, on, onCleanup, onMount, Show, Switch } from 'solid-js';
import type { App, NoteVersion } from '../stores/app';
import { RichEditor, normalizeHtml } from '../components/Editor';
import type { Editor as TiptapEditor } from '@tiptap/core';
import { Dropdown } from '../components/Overlays';
import { AttachmentPanel } from '../components/AttachmentPanel';
import { AudioRecorder } from '../components/AudioRecorder';
import { SketchPad } from '../components/SketchPad';
import { ShareDialog } from '../components/ShareDialog';
import { PresenceBar } from '../components/PresenceBar';
import { CommentsPanel } from '../components/CommentsPanel';
import { AiPanel } from '../components/AiPanel';
import { errorMessage } from '../lib/api';
import { HASHTAG_RE, extractHashtags, getHashtagMode, hashtagSource, isHashtagName } from '../lib/markdown';
import { htmlToText } from '../lib/html';
import {
  IconBook, IconChevron, IconCloud, IconCopy, IconDownload, IconHistory, IconLock, IconMail, IconMessage, IconMore,
  IconPaperclip, IconShare, IconSparkle, IconStar, IconTag, IconTrash, IconX,
} from '../components/Icons';

type Panel = null | 'attachments' | 'history' | 'comments' | 'ai';

const SAVE_DEBOUNCE_MS = 600;
const SNAPSHOT_EVERY_MS = 5 * 60 * 1000;

export function NoteEditor(props: { app: App }) {
  const app = props.app;
  const [aiOn, setAiOn] = createSignal(false);
  onMount(async () => {
    try {
      setAiOn((await app.aiGetSettings()).enabled);
    } catch {
      /* AI is optional */
    }
  });

  return (
    <div class="note-editor">
      <Show
        when={app.selectedNote() ? app.selectedNoteId() : null}
        keyed
        fallback={
          <div class="empty-state">
            <IconBook size={36} />
            <div>Select a note, or create a new one.</div>
            <button class="btn btn-primary" onClick={() => app.createNote('', '')}>
              New note
            </button>
          </div>
        }
      >
        {(nid: string) => <NoteEditorInner app={app} noteId={nid} aiOn={aiOn()} />}
      </Show>
    </div>
  );
}

function NoteEditorInner(props: { app: App; noteId: string; aiOn: boolean }) {
  const app = props.app;
  const id = props.noteId;
  const note = () => app.notes().find((n) => n.id === id);
  const [panel, setPanel] = createSignal<Panel>(null);
  const [sharing, setSharing] = createSignal(false);
  const [title, setTitle] = createSignal(note()?.title ?? '');
  const [content, { refetch: refetchContent }] = createResource(() => app.getNoteContent(id));

  // pending edits, flushed by debounce, on note switch and on unmount
  let pendingHtml: string | null = null;
  let pendingText = '';
  let titleDirty = false;
  let timer: number | undefined;
  let lastSnapshot = Date.now();
  let changedSinceSnapshot = false;

  // What the editor started from (the last version it loaded or saved). A
  // save sends it along, so a change that arrived from another computer in
  // the meantime is merged instead of overwritten.
  let baseHtml: string | null = null;
  let baseTitle: string = note()?.title ?? '';
  createEffect(() => {
    const c = content();
    if (c && !c.encrypted) baseHtml = c.html;
  });

  async function flush() {
    if (timer) {
      clearTimeout(timer);
      timer = undefined;
    }
    if (pendingHtml === null && !titleDirty) return;
    const n = note();
    if (!n) return;
    const html = pendingHtml ?? baseHtml ?? content()?.html ?? '';
    const text = pendingHtml !== null ? pendingText : n.body_text;
    pendingHtml = null;
    titleDirty = false;
    const sentTitle = title();
    const saved = await app.saveNoteContent(id, sentTitle, html, text, baseHtml, baseTitle);
    if (saved) {
      baseTitle = saved.title;
      if (saved.title !== sentTitle && !titleDirty) setTitle(saved.title);
      if (saved.body_html != null && pendingHtml === null) {
        // Merged with another computer's edit: show the merged note.
        showRemoteHtml(saved.body_html);
        baseHtml = saved.body_html;
      } else {
        // If typing continued meanwhile, the next save merges from here.
        baseHtml = html;
      }
    }
    lastText = hashtagSource(html, text);
    void syncHashtags(lastText, false);
    changedSinceSnapshot = true;
    if (Date.now() - lastSnapshot > SNAPSHOT_EVERY_MS) await snapshot();
  }
  // #hashtags become tags (by default only in the first line under the title;
  // see HashtagMode). Tags that came from a hashtag are removed
  // again when the hashtag is deleted from the text; tags added by hand stay.
  let lastText: string | null = null;
  let hashtagNames: Set<string> | null = null; // lowercased, as of the last full sync
  let syncing = Promise.resolve();
  function syncHashtags(text: string, complete: boolean) {
    syncing = syncing.then(() => doSyncHashtags(text, complete)).catch((e) => console.error('hashtags', e));
    return syncing;
  }
  async function doSyncHashtags(text: string, complete: boolean) {
    if (encrypted()) return;
    const found = extractHashtags(text, complete);
    const foundKeys = new Set(found.map((t) => t.toLowerCase()));
    const current = app.noteTagIds(id);
    const next = new Set(current);
    for (const name of found) {
      const tag = await app.createTag(name);
      next.add(tag.id);
    }
    if (complete && hashtagNames) {
      for (const gone of hashtagNames) {
        if (foundKeys.has(gone)) continue;
        const tag = app.tags().find((t) => t.name.toLowerCase() === gone);
        if (tag) next.delete(tag.id);
      }
    }
    hashtagNames = complete ? foundKeys : new Set([...(hashtagNames ?? []), ...foundKeys]);
    if (next.size !== current.length || current.some((t) => !next.has(t))) await app.setNoteTags(id, [...next]);
  }
  // Existing notes: pick up hashtags already in the text when the note opens.
  createEffect(() => {
    const c = content();
    if (!c || c.encrypted || lastText !== null) return;
    lastText = hashtagSource(c.html, htmlToText(c.html));
    if (lastText.includes('#')) void syncHashtags(lastText, true);
  });
  // Removing a tag chip also removes its #hashtag from the note text, so the
  // tag doesn't come straight back on the next save.
  let editorInstance: TiptapEditor | undefined;
  function removeTag(tagId: string, name: string) {
    const ed = editorInstance;
    const key = name.toLowerCase();
    if (ed && !ed.isDestroyed) {
      const esc = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      const re = new RegExp(`(^|[\\s([{,;])#${esc}(?=$|[\\s)\\]},;:.!?])`, 'giu');
      const ranges: [number, number][] = [];
      ed.state.doc.descendants((node, pos, parent) => {
        if (!node.isText || !node.text) return;
        if (parent?.type.name === 'codeBlock' || node.marks.some((m) => m.type.name === 'code')) return;
        for (const m of node.text.matchAll(re)) {
          const from = pos + (m.index ?? 0) + m[1].length;
          let to = from + name.length + 1;
          if (node.text[to - pos] === ' ') to += 1; // drop one following space
          ranges.push([from, to]);
        }
      });
      if (ranges.length) {
        const tr = ed.state.tr;
        for (const [from, to] of ranges.reverse()) tr.delete(from, to);
        ed.view.dispatch(tr);
      }
    }
    hashtagNames?.delete(key);
    void app.setNoteTags(id, app.noteTagIds(id).filter((x) => x !== tagId));
  }
  // Tags added from the tag bar (here or from the note list) are written into
  // the note's tag line as #hashtags, so the chips and the text match. Only
  // newly added tags are inserted (plus any missing ones when the note
  // opens); deleting a #hashtag from the text still removes its tag.
  const [editorReady, setEditorReady] = createSignal(false);
  let knownTagIds: Set<string> | null = null;
  createEffect(() => {
    const ids = app.noteTagIds(id);
    if (!editorReady()) return;
    const prev = knownTagIds;
    knownTagIds = new Set(ids);
    const added = prev ? ids.filter((x) => !prev.has(x)) : ids;
    const names = added.map((tid) => app.tags().find((t) => t.id === tid)?.name).filter((n): n is string => !!n);
    if (names.length) insertHashtags(names);
  });
  function insertHashtags(names: string[]) {
    const ed = editorInstance;
    if (!ed || ed.isDestroyed || !ed.isEditable || encrypted() || getHashtagMode() === 'off') return;
    const present = new Set(extractHashtags(hashtagSource(ed.getHTML(), ed.getText()) + ' ', true).map((t) => t.toLowerCase()));
    const missing = names.filter((n) => isHashtagName(n) && !present.has(n.toLowerCase()));
    if (!missing.length) return;
    const add = missing.map((n) => '#' + n).join(' ');
    const { state } = ed;
    const first = state.doc.firstChild;
    const tr = state.tr;
    // End position of the last #hashtag in the first paragraph (the tag line).
    let lastEnd = -1;
    if (first && first.type.name === 'paragraph') {
      first.descendants((node, pos) => {
        if (!node.isText || !node.text || node.marks.some((m) => m.type.name === 'code')) return;
        for (const m of node.text.matchAll(new RegExp(HASHTAG_RE.source, 'gu'))) {
          lastEnd = 1 + pos + (m.index ?? 0) + m[0].length;
        }
      });
    }
    if (lastEnd > 0) {
      tr.insertText(' ' + add, lastEnd);
    } else if (first && first.type.name === 'paragraph' && first.content.size === 0) {
      tr.insertText(add, 1);
    } else {
      tr.insert(0, state.schema.nodes.paragraph.create(null, state.schema.text(add)));
    }
    for (const n of missing) hashtagNames?.add(n.toLowerCase());
    ed.view.dispatch(tr.setMeta('addToHistory', true));
  }
  function fullHashtagSync() {
    const text = lastText ?? (pendingHtml !== null ? hashtagSource(pendingHtml, pendingText) : null);
    if (text !== null) void syncHashtags(text, true);
  }

  async function snapshot() {
    if (!changedSinceSnapshot) return;
    try {
      await app.snapshotNote(id);
      lastSnapshot = Date.now();
      changedSinceSnapshot = false;
    } catch {
      /* versioning is best-effort */
    }
  }
  /** Replace the editor content without a save, keeping the cursor nearby. */
  function showRemoteHtml(html: string) {
    const ed = editorInstance;
    if (!ed || ed.isDestroyed) return;
    if (normalizeHtml(html) === normalizeHtml(ed.getHTML())) return;
    const { from, to } = ed.state.selection;
    const fromEnd = ed.state.doc.content.size - to;
    const before = ed.state.doc.textBetween(0, from, '\n');
    ed.commands.setContent(normalizeHtml(html), { emitUpdate: false });
    const size = ed.state.doc.content.size;
    // Keep the cursor where it was if the text before it didn't change,
    // otherwise keep its distance from the end (edits above it).
    const sameBefore = from <= size && ed.state.doc.textBetween(0, from, '\n') === before;
    const pos = sameBefore ? from : Math.max(0, size - fromEnd);
    const pos2 = sameBefore ? Math.min(to, size) : pos;
    try {
      ed.commands.setTextSelection({ from: Math.min(pos, size), to: Math.min(pos2, size) });
    } catch {
      /* keep the default selection */
    }
  }

  // Another computer changed this note (shared notebook): bring it in.
  createEffect(
    on(
      app.remoteChange,
      (rc) => {
        if (!rc.ids.includes(id)) return;
        void pullRemote();
      },
      { defer: true },
    ),
  );
  async function pullRemote() {
    if (pendingHtml !== null || titleDirty) {
      await flush(); // the save merges both sides and returns the result
      return;
    }
    const n = note();
    if (n && n.title !== title()) setTitle(n.title);
    if (n) baseTitle = n.title;
    try {
      const c = await app.getNoteContent(id);
      if (c.encrypted !== !!content()?.encrypted) {
        await refetchContent();
        return;
      }
      if (c.encrypted || pendingHtml !== null) return;
      if (c.html !== baseHtml) {
        showRemoteHtml(c.html);
        baseHtml = c.html;
      }
    } catch {
      /* the note may have been removed on the other computer */
    }
  }

  function schedule() {
    app.setSaveState('saving');
    if (timer) clearTimeout(timer);
    timer = window.setTimeout(flush, SAVE_DEBOUNCE_MS);
  }
  const beforeUnload = () => void flush();
  window.addEventListener('beforeunload', beforeUnload);
  onCleanup(() => {
    window.removeEventListener('beforeunload', beforeUnload);
    void flush().then(() => { fullHashtagSync(); return snapshot(); });
  });

  const notebookName = createMemo(() => app.notebooks().find((n) => n.id === note()?.notebook_id)?.name ?? 'No notebook');
  const noteTags = createMemo(() => app.noteTagIds(id).map((tid) => app.tags().find((t) => t.id === tid)).filter(Boolean));

  async function addTag(name: string) {
    const clean = name.trim().replace(/^#/, '');
    if (!clean) return;
    const tag = await app.createTag(clean);
    const ids = app.noteTagIds(id);
    if (!ids.includes(tag.id)) await app.setNoteTags(id, [...ids, tag.id]);
  }

  async function doExport(format: 'md' | 'html' | 'enex' | 'pdf' | 'txt') {
    await flush();
    try {
      const path = await app.exportNote(id, format);
      app.toast(`Exported to ${path}`, 'success');
    } catch (e) {
      app.fail('Export failed', e);
    }
  }

  async function doEmail() {
    await flush();
    const html = editorInstance ? editorInstance.getHTML() : content()?.html ?? '';
    app.openEmailDialog(title() || note()?.title || '', htmlToText(html));
  }

  async function doEncrypt() {
    await flush();
    const ok = await app.confirmAction('Encrypt this note?', {
      message: 'The note body is encrypted with your library passphrase and becomes read-only until you decrypt it. Search will no longer see its contents.',
      confirmLabel: 'Encrypt',
    });
    if (!ok) return;
    if (!(await app.ensureUnlocked())) return;
    try {
      await app.encryptNote(id);
      await refetchContent();
      app.toast('Note encrypted', 'success');
    } catch (e) {
      app.fail('Could not encrypt', e);
    }
  }
  async function doDecrypt() {
    if (!(await app.ensureUnlocked())) return;
    try {
      await app.decryptNote(id);
      await refetchContent();
      app.toast('Note decrypted', 'success');
    } catch (e) {
      app.fail('Could not decrypt', e);
    }
  }

  async function doTrash() {
    await flush();
    await app.deleteNote(id);
  }

  const encrypted = () => !!(note()?.encrypted || content()?.encrypted);
  const saveLabel = () => {
    const s = app.saveState();
    return s === 'saving' ? 'Saving…' : s === 'saved' ? 'Saved' : s === 'error' ? 'Not saved' : '';
  };

  return (
    <div class="flex" style={{ flex: '1', 'min-height': '0', 'min-width': '0' }}>
      <div class="flex flex-col" style={{ flex: '1', 'min-width': '0' }}>
        {/* Top bar: notebook, tags, actions */}
        <div class="editor-topbar">
          <Dropdown
            align="left"
            trigger={(toggle) => (
              <button class="btn btn-sm btn-ghost" onClick={toggle} title="Move to notebook" aria-label={`Notebook: ${notebookName()}`}>
                <IconBook size={14} /> <span style={{ 'max-width': '160px', overflow: 'hidden', 'text-overflow': 'ellipsis' }}>{notebookName()}</span>
                <IconChevron size={12} />
              </button>
            )}
          >
            {(close) => (
              <div style={{ 'max-height': '320px', 'overflow-y': 'auto' }}>
                <For each={app.notebooks()}>
                  {(nb) => (
                    <button
                      class="menu-item"
                      onClick={async () => {
                        close();
                        await flush();
                        await app.moveNote(id, nb.id);
                      }}
                    >
                      <IconBook size={14} /> <span class="flex-1">{nb.name}</span>
                      <Show when={nb.id === note()?.notebook_id}>✓</Show>
                    </button>
                  )}
                </For>
                <div class="menu-sep" />
                <button
                  class="menu-item"
                  onClick={async () => {
                    close();
                    const name = await app.promptText('New notebook', { placeholder: 'Notebook name', message: 'Saved in your Jotly library on this computer, and copied to your backup folder (for example OneDrive) when cloud backup is on.', confirmLabel: 'Create and move' });
                    if (!name) return;
                    const nb = await app.createNotebook(name);
                    await flush();
                    await app.moveNote(id, nb.id);
                  }}
                >
                  + New notebook…
                </button>
              </div>
            )}
          </Dropdown>

          <div class="tag-row">
            <For each={noteTags()}>
              {(t) => (
                <span class="chip tag-chip">
                  <IconTag size={11} /> {t!.name}
                  <button class="tag-chip-x" title={`Remove tag "${t!.name}" from this note`} aria-label={`Remove tag ${t!.name}`} onClick={() => removeTag(t!.id, t!.name)}>
                    <IconX size={10} />
                  </button>
                </span>
              )}
            </For>
            <TagAdder app={app} existing={app.noteTagIds(id)} onAdd={addTag} />
          </div>

          <Show when={app.sharedInfo(note()?.notebook_id)}>
            {(sh) => (
              <span
                class="chip"
                classList={{ 'sync-chip-error': !!sh().last_error }}
                title={sh().last_error ? `Sync problem: ${sh().last_error}` : `Shared notebook. Changes sync through ${sh().folder}`}
              >
                <IconCloud size={12} /> {sh().last_error ? 'Sync problem' : 'Synced'}
              </span>
            )}
          </Show>
          <span class="save-state" aria-live="polite">{saveLabel()}</span>
          <PresenceBar app={app} noteId={id} />
          <button
            class="icon-btn"
            classList={{ active: !!note()?.pinned }}
            title={note()?.pinned ? 'Remove from shortcuts' : 'Add to shortcuts'}
            aria-label={note()?.pinned ? 'Remove from shortcuts' : 'Add to shortcuts'}
            onClick={async () => {
              await flush();
              await app.setPinned(id, !note()?.pinned);
            }}
          >
            <IconStar />
          </button>
          <button class="icon-btn" classList={{ active: panel() === 'attachments' }} title="Attachments" aria-label="Attachments" onClick={() => setPanel(panel() === 'attachments' ? null : 'attachments')}>
            <IconPaperclip />
          </button>
          <button class="icon-btn" classList={{ active: panel() === 'history' }} title="Version history" aria-label="Version history" onClick={async () => { await flush(); await snapshot(); setPanel(panel() === 'history' ? null : 'history'); }}>
            <IconHistory />
          </button>
          <button class="icon-btn" classList={{ active: panel() === 'comments' }} title="Comments" aria-label="Comments" onClick={() => setPanel(panel() === 'comments' ? null : 'comments')}>
            <IconMessage />
          </button>
          <Show when={props.aiOn}>
            <button class="icon-btn" classList={{ active: panel() === 'ai' }} title="AI assistant" aria-label="AI assistant" onClick={() => setPanel(panel() === 'ai' ? null : 'ai')}>
              <IconSparkle />
            </button>
          </Show>
          <button class="icon-btn" title="Share" aria-label="Share" onClick={() => setSharing(true)}>
            <IconShare />
          </button>
          <Dropdown
            trigger={(toggle) => (
              <button class="icon-btn" title="More actions" aria-label="More actions" onClick={toggle}>
                <IconMore />
              </button>
            )}
          >
            {(close) => (
              <>
                <button class="menu-item" onClick={async () => { close(); await flush(); await app.duplicateNote(id); }}>
                  <IconCopy size={14} /> Duplicate
                </button>
                <button
                  class="menu-item"
                  onClick={async () => {
                    close();
                    await flush();
                    const name = await app.promptText('Save as template', { value: note()?.title || 'My template', confirmLabel: 'Save template' });
                    if (!name) return;
                    try {
                      await app.saveNoteAsTemplate(id, name);
                      await app.loadTemplates();
                      app.toast('Template saved', 'success');
                    } catch (e) {
                      app.fail('Could not save template', e);
                    }
                  }}
                >
                  <IconCopy size={14} /> Save as template
                </button>
                <Show when={!encrypted()}>
                  <button class="menu-item" onClick={() => { close(); void doEmail(); }}>
                    <IconMail size={14} /> Email note…
                  </button>
                </Show>
                <div class="menu-sep" />
                <div class="nav-heading" style={{ padding: '4px 10px' }}>Export</div>
                <button class="menu-item" onClick={() => { close(); doExport('pdf'); }}><IconDownload size={14} /> PDF</button>
                <button class="menu-item" onClick={() => { close(); doExport('md'); }}><IconDownload size={14} /> Markdown</button>
                <button class="menu-item" onClick={() => { close(); doExport('html'); }}><IconDownload size={14} /> HTML</button>
                <button class="menu-item" onClick={() => { close(); doExport('enex'); }}><IconDownload size={14} /> Evernote (.enex)</button>
                <button class="menu-item" onClick={() => { close(); doExport('txt'); }}><IconDownload size={14} /> Plain text</button>
                <div class="menu-sep" />
                <Show
                  when={encrypted()}
                  fallback={<button class="menu-item" onClick={() => { close(); doEncrypt(); }}><IconLock size={14} /> Encrypt note</button>}
                >
                  <button class="menu-item" onClick={() => { close(); doDecrypt(); }}><IconLock size={14} /> Decrypt note</button>
                </Show>
                <button class="menu-item danger" onClick={() => { close(); doTrash(); }}>
                  <IconTrash size={14} /> Move to trash
                </button>
              </>
            )}
          </Dropdown>
        </div>

        <Switch>
          <Match when={content.loading}>
            <div class="empty-state">Loading…</div>
          </Match>
          <Match when={content.error}>
            <div class="empty-state">Could not open this note: {errorMessage(content.error)}</div>
          </Match>
          <Match when={encrypted()}>
            <div class="editor-scroll">
              <div class="editor-inner">
                <h1 class="title-input">{note()?.title || 'Untitled'}</h1>
                <div class="card flex flex-col items-center gap-2" style={{ 'margin-top': '24px', padding: '32px' }}>
                  <IconLock size={28} />
                  <div style={{ 'font-weight': 600 }}>This note is encrypted</div>
                  <div class="text-sm text-fg-muted text-center">Its contents are protected with your library passphrase. Decrypt it to view and edit.</div>
                  <button class="btn btn-primary" style={{ 'margin-top': '8px' }} onClick={doDecrypt}>
                    Decrypt note
                  </button>
                </div>
              </div>
            </div>
          </Match>
          <Match when={content()}>
            {(c) => (
              <RichEditor
                html={c().html}
                placeholder="Start writing, or type a checklist with [ ] …"
                onChange={(html, text) => {
                  pendingHtml = html;
                  pendingText = text;
                  schedule();
                }}
                requestLink={(cur) => app.promptText('Link', { value: cur, placeholder: 'https://example.com', message: 'Leave empty to remove the link.', confirmLabel: 'Apply' }).then((v) => (v === null && cur ? null : v ?? null))}
                onOpenLink={(href) => void app.openNoteLink(href)}
                onError={(m) => app.toast(m, 'error')}
                onNotice={(m) => app.toast(m, 'info')}
                onBlur={() => void flush().then(fullHashtagSync)}
                onReady={(e) => { editorInstance = e; setEditorReady(true); }}
                header={
                  <>
                    <input
                      ref={(el) => { if (app.consumeFocusTitle(id)) setTimeout(() => el.focus(), 50); }}
                      class="title-input"
                      placeholder="Title"
                      aria-label="Note title"
                      value={title()}
                      onInput={(e) => {
                        setTitle(e.currentTarget.value);
                        titleDirty = true;
                        schedule();
                      }}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault();
                          (e.currentTarget.closest('.editor-inner')?.querySelector('.ProseMirror') as HTMLElement | null)?.focus();
                        }
                      }}
                    />
                    <div class="text-caption text-fg-muted" style={{ margin: '2px 0 18px' }}>
                      Edited {new Date(note()?.updated ?? Date.now()).toLocaleString()}
                      <Show when={note()?.created}> · Created {new Date(note()!.created!).toLocaleDateString()}</Show>
                    </div>
                  </>
                }
              />
            )}
          </Match>
        </Switch>
      </div>

      <Show when={panel()}>
        <aside class="side-panel" aria-label="Note details">
          <div class="flex items-center justify-between" style={{ 'margin-bottom': '12px' }}>
            <div class="section-title" style={{ margin: 0 }}>
              {{ attachments: 'Attachments', history: 'Version history', comments: 'Comments', ai: 'AI assistant' }[panel()!]}
            </div>
            <button class="icon-btn" aria-label="Close panel" onClick={() => setPanel(null)}>
              <IconX />
            </button>
          </div>
          <Switch>
            <Match when={panel() === 'attachments'}>
              <AttachmentPanel app={app} noteId={id} />
              <AudioRecorder app={app} noteId={id} />
              <SketchPad app={app} noteId={id} />
            </Match>
            <Match when={panel() === 'history'}>
              <VersionHistory app={app} noteId={id} />
            </Match>
            <Match when={panel() === 'comments'}>
              <CommentsPanel app={app} noteId={id} />
            </Match>
            <Match when={panel() === 'ai'}>
              <AiPanel app={app} noteId={id} />
            </Match>
          </Switch>
        </aside>
      </Show>

      <Show when={sharing()}>
        <ShareDialog app={app} noteId={id} onClose={() => setSharing(false)} />
      </Show>
    </div>
  );
}

function TagAdder(props: { app: App; existing: string[]; onAdd: (name: string) => Promise<void> }) {
  const [open, setOpen] = createSignal(false);
  const [q, setQ] = createSignal('');
  let input: HTMLInputElement | undefined;
  const suggestions = createMemo(() => {
    const s = q().trim().toLowerCase().replace(/^#/, '');
    return props.app
      .tags()
      .filter((t) => !props.existing.includes(t.id) && (!s || t.name.toLowerCase().includes(s)))
      .slice(0, 8);
  });
  async function add(name: string) {
    await props.onAdd(name);
    setQ('');
    input?.focus();
  }
  return (
    <Show
      when={open()}
      fallback={
        <button class="chip" style={{ cursor: 'pointer', color: 'var(--fg-muted)' }} onClick={() => { setOpen(true); queueMicrotask(() => input?.focus()); }}>
          <IconTag size={11} /> Add tag
        </button>
      }
    >
      <div style={{ position: 'relative' }}>
        <input
          ref={input}
          class="input input-sm"
          style={{ width: '150px', height: '24px' }}
          placeholder="Tag name"
          aria-label="Add tag"
          value={q()}
          onInput={(e) => setQ(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && q().trim()) {
              e.preventDefault();
              add(q());
            } else if (e.key === 'Escape') {
              setOpen(false);
              setQ('');
            }
          }}
          onBlur={() => setTimeout(() => { setOpen(false); setQ(''); }, 150)}
        />
        <Show when={suggestions().length > 0}>
          <div class="menu" style={{ left: '0' }}>
            <For each={suggestions()}>
              {(t) => (
                <button class="menu-item" onMouseDown={(e) => e.preventDefault()} onClick={() => add(t.name)}>
                  <IconTag size={12} /> {t.name}
                </button>
              )}
            </For>
          </div>
        </Show>
      </div>
    </Show>
  );
}

function VersionHistory(props: { app: App; noteId: string }) {
  const [versions, { refetch }] = createResource(() => props.app.listNoteVersions(props.noteId));
  const sorted = () => (versions() ?? []).slice().sort((a: NoteVersion, b: NoteVersion) => b.created.localeCompare(a.created));
  return (
    <div class="flex flex-col gap-2">
      <button
        class="btn btn-sm btn-ghost"
        onClick={async () => {
          try {
            await props.app.snapshotNote(props.noteId);
            refetch();
            props.app.toast('Snapshot saved', 'success');
          } catch (e) {
            props.app.fail('Could not save snapshot', e);
          }
        }}
      >
        Save snapshot now
      </button>
      <Show when={!versions.loading} fallback={<div class="text-sm text-fg-muted">Loading…</div>}>
        <Show when={sorted().length > 0} fallback={<div class="text-sm text-fg-muted">No versions yet. Snapshots are saved automatically while you edit.</div>}>
          <For each={sorted()}>
            {(v) => (
              <div class="card flex items-center justify-between" style={{ padding: '8px 10px' }}>
                <div>
                  <div class="text-sm" style={{ 'font-weight': 600 }}>{new Date(v.created).toLocaleString()}</div>
                  <div class="text-caption text-fg-muted">{(v.snapshot_len / 1024).toFixed(1)} KB</div>
                </div>
                <button
                  class="btn btn-sm btn-ghost"
                  onClick={async () => {
                    const ok = await props.app.confirmAction('Restore this version?', {
                      message: 'The current content is replaced. A snapshot of it is kept first so you can go back.',
                      confirmLabel: 'Restore',
                    });
                    if (!ok) return;
                    try {
                      await props.app.snapshotNote(props.noteId);
                      await props.app.restoreNoteVersion(v.id);
                      // reopen the note so the editor reloads restored content
                      const nid = props.noteId;
                      props.app.setSelectedNoteId(null);
                      queueMicrotask(() => props.app.setSelectedNoteId(nid));
                      props.app.toast('Version restored', 'success');
                    } catch (e) {
                      props.app.fail('Could not restore version', e);
                    }
                  }}
                >
                  Restore
                </button>
              </div>
            )}
          </For>
        </Show>
      </Show>
    </div>
  );
}
