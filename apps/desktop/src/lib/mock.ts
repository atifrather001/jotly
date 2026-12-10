/* eslint-disable @typescript-eslint/no-explicit-any -- browser-only dev mock of the Tauri backend; rows are loosely typed on purpose */
// In-browser demo backend. Mirrors the Tauri command surface closely enough
// for development and UI tests. Never used inside the desktop app.

import { htmlToText } from './html';

type Row = Record<string, any>;
interface Db {
  notebooks: Row[];
  tags: Row[];
  notes: Row[];
  noteTags: { note_id: string; tag_id: string }[];
  saved: Row[];
  tasks: Row[];
  versions: Row[];
  comments: Row[];
  attachments: Row[];
  shares: Row[];
  ai: Row;
}

const KEY = 'jotly-demo-db-v1';
const now = () => new Date().toISOString();
const uid = () =>
  'randomUUID' in crypto ? crypto.randomUUID() : Math.random().toString(16).slice(2) + Date.now().toString(16);

function seed(): Db {
  const t = now();
  const nb1 = { id: uid(), name: 'Personal', stack: null, color: null, updated: t, deleted_at: null };
  const nb2 = { id: uid(), name: 'Work', stack: null, color: null, updated: t, deleted_at: null };
  const tag1 = { id: uid(), name: 'ideas', parent_id: null, color: null, updated: t, deleted_at: null };
  const tag2 = { id: uid(), name: 'todo', parent_id: null, color: null, updated: t, deleted_at: null };
  const welcomeHtml =
    '<p>Jotly keeps your notes <strong>on your device</strong>. Try the toolbar above: <em>headings</em>, lists, checklists, tables, links and code.</p>' +
    '<ul data-type="taskList"><li data-type="taskItem" data-checked="true"><p>Create your first note</p></li><li data-type="taskItem" data-checked="false"><p>Organise notes into notebooks</p></li><li data-type="taskItem" data-checked="false"><p>Tag notes and find them with search</p></li></ul>' +
    '<blockquote><p>Tip: press <code>Ctrl/⌘ K</code> to jump to any note.</p></blockquote>';
  const n1 = {
    id: uid(), notebook_id: nb1.id, title: 'Welcome to Jotly', body_html: welcomeHtml,
    body_text: htmlToText(welcomeHtml), created: t, updated: t, pinned: true, encrypted: false, deleted_at: null,
  };
  const meetHtml = '<h3>Agenda</h3><ol><li><p>Roadmap review</p></li><li><p>Budget</p></li></ol><p>Follow up with the team on Friday.</p>';
  const n2 = {
    id: uid(), notebook_id: nb2.id, title: 'Weekly sync', body_html: meetHtml,
    body_text: htmlToText(meetHtml), created: t, updated: t, pinned: false, encrypted: false, deleted_at: null,
  };
  return {
    notebooks: [nb1, nb2], tags: [tag1, tag2], notes: [n1, n2],
    noteTags: [{ note_id: n1.id, tag_id: tag1.id }, { note_id: n2.id, tag_id: tag2.id }],
    saved: [], tasks: [], versions: [], comments: [], attachments: [], shares: [],
    ai: { enabled: false, base_url: 'http://localhost:11434/v1', model: 'llama3', features: {}, max_context_bytes: 16000 },
  };
}

function load(): Db {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) return JSON.parse(raw);
  } catch { /* ignore */ }
  const db = seed();
  save(db);
  return db;
}
function save(db: Db) {
  try { localStorage.setItem(KEY, JSON.stringify(db)); } catch { /* ignore */ }
}

const dto = (n: Row) => ({
  id: n.id, notebook_id: n.notebook_id ?? undefined, title: n.title, body_text: n.body_text,
  updated: n.updated, created: n.created, pinned: n.pinned, encrypted: n.encrypted, deleted_at: n.deleted_at ?? undefined,
});

function textMatch(n: Row, q: string) {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  const hay = (n.title + ' ' + n.body_text).toLowerCase();
  return words.every((w) => hay.includes(w));
}

export async function mockInvoke(cmd: string, a: Record<string, any>): Promise<unknown> {
  const db = load();
  const done = <T>(v: T) => { save(db); return v; };
  const find = (id: string) => {
    const n = db.notes.find((x) => x.id === id);
    if (!n) throw 'note not found';
    return n;
  };
  switch (cmd) {
    case 'health': return { ok: true, version: 'demo' };
    // notebooks
    case 'list_notebooks': return db.notebooks.filter((n) => !n.deleted_at);
    case 'create_notebook': {
      const nb = { id: uid(), name: a.name, stack: a.stack ?? null, color: a.color ?? null, updated: now(), deleted_at: null };
      db.notebooks.push(nb); return done(nb);
    }
    case 'update_notebook': {
      const nb = db.notebooks.find((n) => n.id === a.id); if (!nb) throw 'notebook not found';
      Object.assign(nb, { name: a.name, stack: a.stack ?? null, color: a.color ?? null, updated: now() }); return done(nb);
    }
    case 'delete_notebook': {
      const nb = db.notebooks.find((n) => n.id === a.id); if (nb) nb.deleted_at = now(); return done(null);
    }
    // tags
    case 'list_tags': return db.tags.filter((t) => !t.deleted_at);
    case 'create_tag': {
      const t = { id: uid(), name: a.name, parent_id: a.parentId ?? null, color: a.color ?? null, updated: now(), deleted_at: null };
      db.tags.push(t); return done(t);
    }
    case 'update_tag': {
      const t = db.tags.find((x) => x.id === a.id); if (!t) throw 'tag not found';
      Object.assign(t, { name: a.name, updated: now() }); return done(t);
    }
    case 'delete_tag': {
      const t = db.tags.find((x) => x.id === a.id); if (t) t.deleted_at = now();
      db.noteTags = db.noteTags.filter((p) => p.tag_id !== a.id); return done(null);
    }
    // notes
    case 'list_notes': return db.notes.filter((n) => !n.deleted_at).sort((x, y) => y.updated.localeCompare(x.updated)).map(dto);
    case 'list_trashed_notes': return db.notes.filter((n) => n.deleted_at).map(dto);
    case 'get_note': { const n = db.notes.find((x) => x.id === a.id); return n ? dto(n) : null; }
    case 'get_note_content': { const n = find(a.id); return { id: n.id, html: n.encrypted ? '' : n.body_html ?? '', encrypted: n.encrypted }; }
    case 'create_note': {
      const t = now();
      const n = { id: uid(), notebook_id: a.notebookId ?? null, title: a.title, body_html: a.bodyHtml ?? '', body_text: a.body ?? '',
        created: t, updated: t, pinned: false, encrypted: false, deleted_at: null };
      db.notes.push(n); return done(dto(n));
    }
    case 'update_note': {
      const n = find(a.id);
      if (n.encrypted) throw 'note is encrypted; decrypt it before editing';
      n.title = a.title; n.notebook_id = a.notebookId ?? null; n.body_text = a.body;
      if (a.bodyHtml !== undefined && a.bodyHtml !== null) n.body_html = a.bodyHtml;
      if (a.pinned !== undefined && a.pinned !== null) n.pinned = a.pinned;
      n.updated = now(); return done(dto(n));
    }
    case 'move_note': { const n = find(a.id); n.notebook_id = a.notebookId ?? null; n.updated = now(); return done(dto(n)); }
    case 'soft_delete_note': { find(a.id).deleted_at = now(); return done(null); }
    case 'restore_note': { find(a.id).deleted_at = null; return done(null); }
    case 'purge_note': {
      db.notes = db.notes.filter((n) => n.id !== a.id); db.noteTags = db.noteTags.filter((p) => p.note_id !== a.id); return done(null);
    }
    case 'empty_trash': {
      const ids = new Set(db.notes.filter((n) => n.deleted_at).map((n) => n.id));
      db.notes = db.notes.filter((n) => !ids.has(n.id)); db.noteTags = db.noteTags.filter((p) => !ids.has(p.note_id));
      return done(ids.size);
    }
    case 'set_note_tags': {
      db.noteTags = db.noteTags.filter((p) => p.note_id !== a.noteId);
      for (const t of a.tagIds as string[]) db.noteTags.push({ note_id: a.noteId, tag_id: t });
      return done(null);
    }
    case 'get_note_tags': {
      const ids = new Set(db.noteTags.filter((p) => p.note_id === a.noteId).map((p) => p.tag_id));
      return db.tags.filter((t) => ids.has(t.id) && !t.deleted_at);
    }
    case 'list_note_tag_pairs': return db.noteTags;
    case 'get_note_backlinks': return [];
    case 'sync_note_links': return [];
    // search
    case 'search_notes':
      return db.notes.filter((n) => !n.deleted_at && !n.encrypted && textMatch(n, a.query)).map((n) => ({ id: n.id, title: n.title, score: 1 }));
    case 'search_with_filters': {
      const f = a.filters ?? {};
      const text = (f.text ?? '').replace(/\b(notebook|tag|created|updated|todo|intitle|any):\S+/g, '').trim();
      const hits = db.notes.filter((n) => !n.deleted_at && !n.encrypted && (!text || textMatch(n, text))
        && (!f.notebook_id || n.notebook_id === f.notebook_id)
        && (!f.tag_ids?.length || f.tag_ids.every((t: string) => db.noteTags.some((p) => p.note_id === n.id && p.tag_id === t))))
        .map((n) => ({ id: n.id, title: n.title, score: 1 }));
      return { hits, query: f.text ?? '', total: hits.length };
    }
    case 'list_saved_searches': return db.saved;
    case 'create_saved_search': { const s = { id: uid(), name: a.name, query: a.query, updated: now() }; db.saved.push(s); return done(s); }
    case 'delete_saved_search': db.saved = db.saved.filter((s) => s.id !== a.id); return done(null);
    // tasks
    case 'list_tasks': return db.tasks.filter((t) => !t.deleted_at);
    case 'list_tasks_bucket': return db.tasks.filter((t) => !t.deleted_at && !t.done);
    case 'create_task': {
      const t = { id: uid(), note_id: a.noteId ?? null, title: a.title, done: false, due_at: a.dueAt ?? null, remind_at: null,
        repeat_rule: a.repeatRule ?? null, priority: a.priority ?? 'normal', assignee: null, created: now(), updated: now() };
      db.tasks.push(t); return done(t);
    }
    case 'toggle_task': { const t = db.tasks.find((x) => x.id === a.id); if (t) { t.done = a.done; t.updated = now(); } return done(null); }
    case 'delete_task': { const t = db.tasks.find((x) => x.id === a.id); if (t) t.deleted_at = now(); return done(null); }
    case 'create_reminder': return { id: uid(), target_id: a.targetId, target_type: a.targetType, fire_at: a.fireAt };
    case 'due_reminders': case 'list_reminders': return [];
    // templates
    case 'list_templates': return [
      { id: 't1', name: 'Meeting notes', body: '# Meeting notes — {{date}}\n\n## Attendees\n- \n\n## Agenda\n1. \n\n## Action items\n- [ ] ', variables: ['date'], builtin: true, updated: now() },
      { id: 't2', name: 'Daily journal', body: '# Journal — {{date}}\n\n## Grateful for\n- \n\n## Today I will\n- [ ] ', variables: ['date'], builtin: true, updated: now() },
      { id: 't3', name: 'Project plan', body: '# {{title}}\n\n## Goal\n\n## Milestones\n- [ ] \n\n## Risks\n- ', variables: ['title'], builtin: true, updated: now() },
    ];
    case 'render_template':
      return String(a.body ?? '').replace(/\{\{date\}\}/g, new Date().toLocaleDateString()).replace(/\{\{title\}\}/g, a.title ?? '');
    case 'save_note_as_template': return { id: uid(), name: a.name, body: '', variables: [], builtin: false, updated: now() };
    // versions
    case 'snapshot_note': {
      const n = find(a.noteId);
      const v = { id: uid(), note_id: n.id, html: n.body_html, text: n.body_text, snapshot_len: (n.body_html ?? '').length, created: now(), author: a.author ?? null };
      db.versions.push(v); return done(v);
    }
    case 'list_note_versions':
      return db.versions.filter((v) => v.note_id === a.noteId).sort((x, y) => y.created.localeCompare(x.created));
    case 'restore_note_version': {
      const v = db.versions.find((x) => x.id === a.versionId); if (!v) throw 'version not found';
      const n = find(v.note_id); n.body_html = v.html; n.body_text = v.text; n.updated = now(); return done(null);
    }
    // import / export / backups
    case 'import_enex_cmd': {
      const docs = [...String(a.xml).matchAll(/<note>([\s\S]*?)<\/note>/g)];
      for (const m of docs) {
        const title = /<title>([\s\S]*?)<\/title>/.exec(m[1])?.[1] ?? 'Untitled';
        const content = /<content>(?:<!\[CDATA\[)?([\s\S]*?)(?:\]\]>)?<\/content>/.exec(m[1])?.[1] ?? '';
        const html = content.replace(/<\?xml[^>]*\?>/g, '').replace(/<!DOCTYPE[^>]*>/g, '').replace(/<\/?en-note[^>]*>/g, '');
        db.notes.push({ id: uid(), notebook_id: null, title, body_html: html, body_text: htmlToText(html), created: now(), updated: now(), pinned: false, encrypted: false, deleted_at: null });
      }
      return done({ notes: docs.length, tags: 0, attachments: 0, warnings: [] });
    }
    case 'export_note_cmd': return `~/Downloads/Jotly/${find(a.noteId).title || 'Untitled'}.${a.format}`;
    case 'export_library_cmd': return `~/Downloads/Jotly/jotly-library.${a.format}`;
    case 'export_note_markdown_cmd': case 'export_json_backup_cmd': return a.outputDir ?? a.outputPath ?? '';
    case 'create_backup_cmd': return { path: 'demo-backup.sqlite', created_at: now(), size: JSON.stringify(db).length };
    case 'list_backups_cmd': return [];
    case 'logical_db_hash': return 'demo';
    case 'library_size': return JSON.stringify(db).length;
    // security
    case 'is_locked': case 'lock_library': case 'check_auto_lock': case 'set_app_lock':
      return { locked: false, auto_lock_secs: 0, has_passphrase: true, unlocked: true, app_lock: false };
    case 'unlock_library': return { locked: false, auto_lock_secs: 0, has_passphrase: true, unlocked: true, app_lock: false };
    case 'touch_activity': case 'set_auto_lock': return null;
    case 'get_cloud_backup': return JSON.parse(localStorage.getItem('jotly-demo-cloud') || 'null') ?? { folder: null, interval_minutes: 15, include_markdown: true, last_run: null, last_error: null };
    case 'set_cloud_backup': {
      const cfg = { folder: a.folder ?? null, interval_minutes: a.intervalMinutes, include_markdown: a.includeMarkdown, last_run: null, last_error: null };
      localStorage.setItem('jotly-demo-cloud', JSON.stringify(cfg));
      return cfg;
    }
    case 'cloud_backup_status': return { newer_from: null, this_device: 'Browser' };
    case 'run_cloud_backup': throw new Error('Cloud backup needs the desktop app');
    case 'detect_cloud_folders': return [];
    case 'list_cloud_snapshots': return [];
    case 'restore_cloud_snapshot': throw new Error('Restore needs the desktop app');
    case 'encrypt_note_cmd': { const n = find(a.noteId); n.encrypted = true; return done(null); }
    case 'decrypt_note_cmd': { const n = find(a.noteId); n.encrypted = false; return done(n.body_text); }
    // attachments
    case 'list_attachments': return db.attachments.filter((x) => x.note_id === a.noteId);
    case 'add_attachment': {
      const x = { id: uid(), note_id: a.noteId, hash: uid(), mime: a.mime, size: (a.bytes ?? []).length, filename: a.filename, ocr_status: 'skipped', created: now() };
      db.attachments.push(x); return done(x);
    }
    case 'run_pending_ocr': case 'search_attachment_text': return [];
    case 'extract_pdf_text_cmd': return '';
    // sharing / comments / presence
    case 'list_comments_cmd': return db.comments.filter((c) => c.note_id === a.noteId);
    case 'add_comment_cmd': {
      const c = { id: uid(), note_id: a.noteId, parent_id: null, author: a.author, body: a.body, resolved: false, created: now() };
      db.comments.push(c); return done(c);
    }
    case 'resolve_comment_cmd': { const c = db.comments.find((x) => x.id === a.commentId); if (c) c.resolved = a.resolved; return done(null); }
    case 'create_share_cmd': {
      const s = { id: uid(), token: uid().replace(/-/g, ''), target_type: a.targetType, target_id: a.targetId, password_protected: !!a.password, revoked: false, created: now() };
      db.shares.push(s); return done(s);
    }
    case 'list_shares_cmd': return db.shares.filter((s) => s.target_id === a.targetId);
    case 'revoke_share_cmd': { const s = db.shares.find((x) => x.id === a.shareId); if (s) s.revoked = true; return done(null); }
    case 'grant_access_cmd': return { id: uid(), target_type: a.targetType, target_id: a.targetId, role: a.role, created: now() };
    case 'shared_with_me_cmd': case 'get_presence_cmd': return [];
    case 'set_presence_cmd': return null;
    case 'clipper_info': return { running: false, port: null, pairing_code: null };
    case 'claude_connector_info': return null;
    case 'claude_connector_add': return [];
    // ai
    case 'ai_get_settings': return db.ai;
    case 'ai_set_settings': db.ai = a.settings; return done(null);
    case 'ai_build_prompt': return { system: '', user: '', feature: a.feature, base_url: db.ai.base_url, model: db.ai.model };
    case 'ai_apply_tags': case 'ai_apply_action_items': return [];
    default:
      console.warn('[demo backend] unhandled command', cmd, a);
      return null;
  }
}
