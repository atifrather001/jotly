import { createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { invoke } from '@tauri-apps/api/core';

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
  pinned: boolean;
  deleted_at?: string;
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

function useApp() {
  const [view, setView] = createSignal<View>('notes');
  const [notebooks, setNotebooks] = createStore<Notebook[]>([]);
  const [tags, setTags] = createStore<Tag[]>([]);
  const [notes, setNotes] = createStore<Note[]>([]);
  const [selectedNoteId, setSelectedNoteId] = createSignal<string | null>(null);
  const [loading, setLoading] = createSignal<boolean>(false);

  const selectedNote = () => notes.find((n) => n.id === selectedNoteId()) ?? null;

  async function loadNotebooks() {
    try {
      const list: Notebook[] = await invoke('list_notebooks');
      setNotebooks(list);
    } catch (e) {
      console.error('loadNotebooks', e);
    }
  }

  async function loadTags() {
    try {
      const list: Tag[] = await invoke('list_tags');
      setTags(list);
    } catch (e) {
      console.error('loadTags', e);
    }
  }

  async function loadNotes() {
    setLoading(true);
    try {
      const list: Note[] = await invoke('list_notes');
      setNotes(list);
    } catch (e) {
      console.error('loadNotes', e);
    } finally {
      setLoading(false);
    }
  }

  async function createNotebook(name: string, stack?: string) {
    try {
      const nb: Notebook = await invoke('create_notebook', { name, stack, color: null });
      setNotebooks((prev) => [...prev, nb]);
      return nb;
    } catch (e) {
      console.error('createNotebook', e);
      throw e;
    }
  }

  async function createNote(title: string, body: string, notebook_id?: string) {
    try {
      const note: Note = await invoke('create_note', { title, body, notebookId: notebook_id });
      setNotes((prev) => [note, ...prev]);
      setSelectedNoteId(note.id);
      return note;
    } catch (e) {
      console.error('createNote', e);
      throw e;
    }
  }

  async function updateNote(id: string, title: string, body: string, notebook_id?: string, pinned?: boolean) {
    try {
      const note: Note = await invoke('update_note', { id, title, body, notebookId: notebook_id, pinned });
      setNotes((prev) => prev.map((n) => (n.id === id ? note : n)));
      if (selectedNoteId() === id) {
        // selected note signal updates automatically via store
      }
      return note;
    } catch (e) {
      console.error('updateNote', e);
      throw e;
    }
  }

  async function deleteNote(id: string) {
    try {
      await invoke('soft_delete_note', { id });
      setNotes((prev) => prev.filter((n) => n.id !== id));
      if (selectedNoteId() === id) setSelectedNoteId(null);
    } catch (e) {
      console.error('deleteNote', e);
      throw e;
    }
  }

  async function restoreNote(id: string) {
    try {
      await invoke('restore_note', { id });
      const note: Note | null = await invoke('get_note', { id });
      if (note) {
        setNotes((prev) => [...prev.filter((n) => n.id !== id), note]);
      }
    } catch (e) {
      console.error('restoreNote', e);
      throw e;
    }
  }

  async function moveNote(id: string, notebook_id?: string) {
    try {
      const note: Note = await invoke('move_note', { id, notebookId: notebook_id });
      setNotes((prev) => prev.map((n) => (n.id === id ? note : n)));
      return note;
    } catch (e) {
      console.error('moveNote', e);
      throw e;
    }
  }

  async function setNoteTags(note_id: string, tag_ids: string[]) {
    try {
      await invoke('set_note_tags', { noteId: note_id, tagIds: tag_ids });
    } catch (e) {
      console.error('setNoteTags', e);
      throw e;
    }
  }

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
  async function searchWithFilters(filters: {
    text?: string;
    notebook_id?: string;
    tag_ids?: string[];
  }) {
    try {
      const res: { hits: { id: string; title: string; score: number }[]; query: string; total: number } =
        await invoke('search_with_filters', { filters });
      return res;
    } catch (e) {
      console.error('searchWithFilters', e);
      return { hits: [], query: '', total: 0 };
    }
  }

  // ── Saved searches ──
  const [savedSearches, setSavedSearches] = createStore<SavedSearch[]>([]);

  async function loadSavedSearches() {
    try {
      const list: SavedSearch[] = await invoke('list_saved_searches');
      setSavedSearches(list);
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
      console.error('createSavedSearch', e);
      throw e;
    }
  }

  async function deleteSavedSearch(id: string) {
    try {
      await invoke('delete_saved_search', { id });
      setSavedSearches((prev) => prev.filter((s) => s.id !== id));
    } catch (e) {
      console.error('deleteSavedSearch', e);
      throw e;
    }
  }

  // ── Attachments / OCR ──
  async function listAttachments(noteId: string) {
    const list: Attachment[] = await invoke('list_attachments', { noteId });
    return list;
  }

  async function addAttachment(noteId: string, filename: string, mime: string, bytes: number[]) {
    const dto: Attachment = await invoke('add_attachment', {
      noteId,
      filename,
      mime,
      bytes,
    });
    return dto;
  }

  async function extractPdfText(attachmentId: string) {
    return await invoke('extract_pdf_text_cmd', { attachmentId }) as string;
  }

  async function runPendingOcr() {
    return await invoke('run_pending_ocr') as Attachment[];
  }

  async function searchAttachmentText(query: string) {
    return await invoke('search_attachment_text', { query }) as Attachment[];
  }

  // ── Tasks / reminders ──
  async function listTasksBucket(bucket: string) {
    return await invoke('list_tasks_bucket', { bucket }) as Task[];
  }

  async function listTasks() {
    return await invoke('list_tasks') as Task[];
  }

  async function createTask(title: string, due_at?: string, priority?: string, repeat_rule?: string) {
    return await invoke('create_task', { title, dueAt: due_at, priority, repeatRule: repeat_rule }) as Task;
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
    return await invoke('due_reminders') as { id: string; target_type: string; target_id: string; fire_at: string }[];
  }

  // ── Templates ──
  const [templates, setTemplates] = createStore<Template[]>([]);

  async function loadTemplates() {
    try {
      const list: Template[] = await invoke('list_templates');
      setTemplates(list);
    } catch (e) {
      console.error('loadTemplates', e);
    }
  }

  async function createNoteFromTemplate(template: Template) {
    const rendered: string = await invoke('render_template', { templateId: template.id, title: template.name, body: template.body });
    const titleMatch = rendered.match(/^#\s+(.+)$/m);
    const title = titleMatch ? titleMatch[1].trim() : template.name;
    const body = rendered.replace(/^#\s+.+\n+/, '');
    return await createNote(title, body);
  }

  async function saveNoteAsTemplate(noteId: string, name: string) {
    return await invoke('save_note_as_template', { noteId, name }) as Template;
  }

  async function syncNoteLinks(noteId: string) {
    return await invoke('sync_note_links', { noteId }) as string[];
  }

  // ── Version history ──
  async function listNoteVersions(noteId: string) {
    return await invoke('list_note_versions', { noteId }) as { id: string; note_id: string; snapshot_len: number; created: string }[];
  }
  async function snapshotNote(noteId: string) {
    return await invoke('snapshot_note', { noteId, author: null });
  }
  async function restoreNoteVersion(versionId: string) {
    await invoke('restore_note_version', { versionId });
    await loadNotes();
  }

  // ── Import / export / backup ──
  async function importEnex(xml: string) {
    return await invoke('import_enex_cmd', { xml }) as { notes: number; tags: number; attachments: number; warnings: string[] };
  }
  async function exportNoteMarkdown(noteId: string, outputDir: string) {
    return await invoke('export_note_markdown_cmd', { noteId, outputDir }) as string;
  }
  async function exportJsonBackup(outputPath: string) {
    return await invoke('export_json_backup_cmd', { outputPath }) as string;
  }
  async function createBackup() {
    return await invoke('create_backup_cmd') as { path: string; created_at: string; size: number };
  }
  async function listBackups() {
    return await invoke('list_backups_cmd') as { path: string; created_at: string; size: number }[];
  }
  async function logicalDbHash() {
    return await invoke('logical_db_hash') as string;
  }

  // ── Security / encryption ──
  const [locked, setLocked] = createSignal(false);

  async function refreshLockStatus() {
    const s = await invoke('is_locked') as { locked: boolean; auto_lock_secs: number };
    setLocked(s.locked);
    return s;
  }

  async function unlockLibrary(passphrase: string) {
    const s = await invoke('unlock_library', { passphrase }) as { locked: boolean };
    setLocked(s.locked);
    return s;
  }

  async function lockLibrary() {
    const s = await invoke('lock_library') as { locked: boolean };
    setLocked(s.locked);
    return s;
  }

  async function touchActivity() {
    try { await invoke('touch_activity'); } catch { /* ignore */ }
  }

  async function checkAutoLock() {
    const s = await invoke('check_auto_lock') as { locked: boolean };
    setLocked(s.locked);
    return s;
  }

  async function encryptNote(noteId: string) {
    await invoke('encrypt_note_cmd', { noteId });
    await loadNotes();
  }

  async function decryptNote(noteId: string) {
    const plaintext = await invoke('decrypt_note_cmd', { noteId }) as string;
    await loadNotes();
    return plaintext;
  }

  // ── Sharing / comments / presence ──
  const [comments, setComments] = createStore<Comment[]>([]);
  const [presence, setPresence] = createSignal<Presence[]>([]);

  async function createShare(targetType: string, targetId: string, password?: string, expiresInSecs?: number) {
    return await invoke('create_share_cmd', { targetType, targetId, password, expiresInSecs }) as Share;
  }
  async function listShares(targetId: string) {
    return await invoke('list_shares_cmd', { targetId }) as Share[];
  }
  async function revokeShare(shareId: string) {
    await invoke('revoke_share_cmd', { shareId });
  }
  async function grantAccess(targetType: string, targetId: string, granteeEmail: string, role: string) {
    return await invoke('grant_access_cmd', { targetType, targetId, granteeId: null, granteeEmail, role }) as Grant;
  }
  async function sharedWithMe(granteeId: string) {
    return await invoke('shared_with_me_cmd', { granteeId }) as Grant[];
  }

  async function loadComments(noteId: string) {
    try {
      const list: Comment[] = await invoke('list_comments_cmd', { noteId });
      setComments(list);
    } catch (e) {
      console.error('loadComments', e);
    }
  }
  async function addComment(noteId: string, author: string, body: string, rangeStart?: number, rangeEnd?: number) {
    const c: Comment = await invoke('add_comment_cmd', {
      noteId, author, body, parentId: null, rangeStart, rangeEnd,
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
    } catch { /* presence is best-effort */ }
  }
  async function loadPresence(noteId: string) {
    try {
      const list: Presence[] = await invoke('get_presence_cmd', { noteId });
      setPresence(list);
    } catch { /* ignore */ }
  }

  // ── Optional AI assistant ──
  async function aiGetSettings() {
    return await invoke('ai_get_settings') as AiSettings;
  }
  async function aiSetSettings(settings: AiSettings) {
    await invoke('ai_set_settings', { settings });
  }
  async function aiBuildPrompt(feature: string, noteId: string) {
    return await invoke('ai_build_prompt', { feature, noteId }) as AiPrompt;
  }
  async function aiApplyTags(noteId: string, response: string) {
    return await invoke('ai_apply_tags', { noteId, response }) as string[];
  }
  async function aiApplyActionItems(noteId: string, response: string) {
    return await invoke('ai_apply_action_items', { noteId, response }) as string[];
  }

  async function setPinned(id: string, pinned: boolean) {
    try {
      const note: Note | null = await invoke('get_note', { id });
      if (!note) return;
      await invoke('update_note', { id, title: note.title, body: note.body_text, notebookId: note.notebook_id, pinned });
      setNotes((prev) => prev.map((n) => (n.id === id ? { ...n, pinned } : n)));
    } catch (e) {
      console.error('setPinned', e);
      throw e;
    }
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
    selectedNoteId,
    setSelectedNoteId,
    selectedNote,
    loading,
    setLoading,
    loadNotebooks,
    loadTags,
    loadNotes,
    createNotebook,
    createNote,
    updateNote,
    deleteNote,
    restoreNote,
    moveNote,
    setPinned,
    setNoteTags,
    searchNotes,
    searchWithFilters,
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
    syncNoteLinks,
    listNoteVersions,
    snapshotNote,
    restoreNoteVersion,
    importEnex,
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
  };
}

export { useApp };
