use serde::Serialize;
use tauri::State;

use crate::app_state::AppState;

use jotly_core::EntityId;

// ── DTOs ──────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub ok: bool,
    pub version: &'static str,
}

/// Open the app database using the configured path.
fn open_db(state: &State<'_, AppState>) -> Result<rusqlite::Connection, String> {
    use jotly_store::open;
    let path = state.db_path().map_err(|e| e.to_string())?;
    open(&path).map_err(|e| e.to_string())
}

/// Parse a UUID string.
fn parse_id(s: &str) -> Result<EntityId, String> {
    uuid::Uuid::parse_str(s).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct NotebookDto {
    pub id: String,
    pub name: String,
    pub stack: Option<String>,
    pub color: Option<String>,
    pub updated: String,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TagDto {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub color: Option<String>,
    pub updated: String,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct NoteDto {
    pub id: String,
    pub notebook_id: Option<String>,
    pub title: String,
    pub body_text: String,
    pub updated: String,
    pub pinned: bool,
    pub deleted_at: Option<String>,
    pub encrypted: bool,
    pub created: String,
    /// Set by `update_note` when the saved body was merged with changes that
    /// reached the library meanwhile (another computer): the editor shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_html: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SearchHit {
    pub id: String,
    pub title: String,
    pub score: f64,
}

// ── Health ────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn health(_state: State<'_, AppState>) -> HealthResponse {
    HealthResponse {
        ok: true,
        version: env!("CARGO_PKG_VERSION"),
    }
}

// ── Notebooks ─────────────────────────────────────────────────────────────

#[tauri::command]
pub fn create_notebook(
    state: State<'_, AppState>,
    name: String,
    stack: Option<String>,
    color: Option<String>,
) -> Result<NotebookDto, String> {
    use chrono::Utc;
    use jotly_core::Notebook;
    use jotly_store::NotebookRepo;

    let id = EntityId::now_v7();
    let now = Utc::now();
    let nb = Notebook {
        id,
        name,
        stack,
        parent_id: None,
        color,
        created: now,
        updated: now,
        deleted_at: None,
    };
    let conn = open_db(&state)?;
    let repo = NotebookRepo::new(&conn);
    repo.insert(&nb).map_err(|e| e.to_string())?;
    Ok(NotebookDto {
        id: id.to_string(),
        name: nb.name,
        stack: nb.stack,
        color: nb.color,
        updated: nb.updated.to_rfc3339(),
        deleted_at: None,
    })
}

#[tauri::command]
pub fn list_notebooks(state: State<'_, AppState>) -> Result<Vec<NotebookDto>, String> {
    use jotly_store::NotebookRepo;
    let conn = open_db(&state)?;
    let repo = NotebookRepo::new(&conn);
    let list = repo.list().map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|n| NotebookDto {
            id: n.id.to_string(),
            name: n.name,
            stack: n.stack,
            color: n.color,
            updated: n.updated.to_rfc3339(),
            deleted_at: n.deleted_at.map(|d| d.to_rfc3339()),
        })
        .collect())
}

#[tauri::command]
pub fn update_notebook(
    state: State<'_, AppState>,
    id: String,
    name: String,
    stack: Option<String>,
    color: Option<String>,
) -> Result<NotebookDto, String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use chrono::Utc;

    use jotly_store::NotebookRepo;

    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = NotebookRepo::new(&conn);
    let list = repo.list().map_err(|e| e.to_string())?;
    let mut existing = list
        .into_iter()
        .find(|n| n.id == uuid)
        .ok_or_else(|| "notebook not found".to_string())?;
    existing.name = name;
    existing.stack = stack;
    existing.color = color;
    existing.updated = Utc::now();
    repo.update(&existing).map_err(|e| e.to_string())?;
    Ok(NotebookDto {
        id: existing.id.to_string(),
        name: existing.name,
        stack: existing.stack,
        color: existing.color,
        updated: existing.updated.to_rfc3339(),
        deleted_at: existing.deleted_at.map(|d| d.to_rfc3339()),
    })
}

#[tauri::command]
pub fn delete_notebook(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::NotebookRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = NotebookRepo::new(&conn);
    repo.soft_delete(uuid)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn restore_notebook(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::NotebookRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = NotebookRepo::new(&conn);
    repo.restore(uuid).map(|_| ()).map_err(|e| e.to_string())
}

// ── Tags ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn create_tag(
    state: State<'_, AppState>,
    name: String,
    parent_id: Option<String>,
    color: Option<String>,
) -> Result<TagDto, String> {
    use chrono::Utc;
    use jotly_core::Tag;
    use jotly_store::TagRepo;

    let id = EntityId::now_v7();
    let now = Utc::now();
    let pid = parent_id.as_ref().and_then(|s| parse_id(s).ok());
    let tag = Tag {
        id,
        name,
        parent_id: pid,
        color,
        created: now,
        updated: now,
        deleted_at: None,
    };
    let conn = open_db(&state)?;
    let repo = TagRepo::new(&conn);
    repo.insert(&tag).map_err(|e| e.to_string())?;
    Ok(TagDto {
        id: id.to_string(),
        name: tag.name,
        parent_id: tag.parent_id.map(|i| i.to_string()),
        color: tag.color,
        updated: tag.updated.to_rfc3339(),
        deleted_at: None,
    })
}

#[tauri::command]
pub fn list_tags(state: State<'_, AppState>) -> Result<Vec<TagDto>, String> {
    use jotly_store::TagRepo;
    let conn = open_db(&state)?;
    let repo = TagRepo::new(&conn);
    let list = repo.list().map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|t| TagDto {
            id: t.id.to_string(),
            name: t.name,
            parent_id: t.parent_id.map(|i| i.to_string()),
            color: t.color,
            updated: t.updated.to_rfc3339(),
            deleted_at: t.deleted_at.map(|d| d.to_rfc3339()),
        })
        .collect())
}

#[tauri::command]
pub fn update_tag(
    state: State<'_, AppState>,
    id: String,
    name: String,
    parent_id: Option<String>,
    color: Option<String>,
) -> Result<TagDto, String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use chrono::Utc;

    use jotly_store::TagRepo;

    let uuid = parse_id(&id)?;
    let pid = parent_id.as_ref().and_then(|s| parse_id(s).ok());
    let conn = open_db(&state)?;
    let repo = TagRepo::new(&conn);
    let list = repo.list().map_err(|e| e.to_string())?;
    let mut existing = list
        .into_iter()
        .find(|t| t.id == uuid)
        .ok_or_else(|| "tag not found".to_string())?;
    existing.name = name;
    existing.parent_id = pid;
    existing.color = color;
    existing.updated = Utc::now();
    repo.update(&existing).map_err(|e| e.to_string())?;
    Ok(TagDto {
        id: existing.id.to_string(),
        name: existing.name,
        parent_id: existing.parent_id.map(|i| i.to_string()),
        color: existing.color,
        updated: existing.updated.to_rfc3339(),
        deleted_at: existing.deleted_at.map(|d| d.to_rfc3339()),
    })
}

#[tauri::command]
pub fn delete_tag(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::TagRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = TagRepo::new(&conn);
    repo.soft_delete(uuid)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn restore_tag(state: State<'_, AppState>, id: String) -> Result<(), String> {
    use jotly_store::TagRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = TagRepo::new(&conn);
    repo.restore(uuid).map(|_| ()).map_err(|e| e.to_string())
}

// ── Notes ─────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn create_note(
    state: State<'_, AppState>,
    title: String,
    body: String,
    notebook_id: Option<String>,
    body_html: Option<String>,
) -> Result<NoteDto, String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use chrono::Utc;
    use jotly_core::Note;
    use jotly_store::NoteRepo;

    let id = EntityId::now_v7();
    let now = Utc::now();
    let nb_id = notebook_id.as_ref().and_then(|s| parse_id(s).ok());
    let (ydoc, text) = body_storage(&body, body_html.as_deref());
    let note = Note {
        id,
        notebook_id: nb_id,
        title,
        body_ydoc: ydoc,
        body_text: text,
        created: now,
        updated: now,
        pinned: false,
        encrypted: false,
        source_url: None,
        location: None,
        deleted_at: None,
    };
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    repo.insert(&note).map_err(|e| e.to_string())?;
    Ok(NoteDto {
        id: id.to_string(),
        notebook_id: note.notebook_id.map(|i| i.to_string()),
        title: note.title,
        body_text: note.body_text,
        updated: note.updated.to_rfc3339(),
        pinned: note.pinned,
        encrypted: note.encrypted,
        created: note.created.to_rfc3339(),
        body_html: None,
        deleted_at: None,
    })
}

#[tauri::command]
pub fn list_notes(state: State<'_, AppState>) -> Result<Vec<NoteDto>, String> {
    use jotly_store::NoteRepo;
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    let list = repo.list().map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|n| NoteDto {
            id: n.id.to_string(),
            notebook_id: n.notebook_id.map(|i| i.to_string()),
            title: n.title,
            body_text: n.body_text.clone(),
            updated: n.updated.to_rfc3339(),
            pinned: n.pinned,
            encrypted: n.encrypted,
            created: n.created.to_rfc3339(),
            body_html: None,
            deleted_at: n.deleted_at.map(|d| d.to_rfc3339()),
        })
        .collect())
}

#[tauri::command]
pub fn list_trashed_notes(state: State<'_, AppState>) -> Result<Vec<NoteDto>, String> {
    use jotly_store::NoteRepo;
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    let list = repo.list_trashed().map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|n| NoteDto {
            id: n.id.to_string(),
            notebook_id: n.notebook_id.map(|i| i.to_string()),
            title: n.title,
            body_text: n.body_text.clone(),
            updated: n.updated.to_rfc3339(),
            pinned: n.pinned,
            encrypted: n.encrypted,
            created: n.created.to_rfc3339(),
            body_html: None,
            deleted_at: n.deleted_at.map(|d| d.to_rfc3339()),
        })
        .collect())
}

#[tauri::command]
pub fn get_note(state: State<'_, AppState>, id: String) -> Result<Option<NoteDto>, String> {
    use jotly_store::NoteRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    let note = repo.get(uuid).map_err(|e| e.to_string())?;
    Ok(note.map(|n| NoteDto {
        id: n.id.to_string(),
        notebook_id: n.notebook_id.map(|i| i.to_string()),
        title: n.title,
        body_text: n.body_text,
        updated: n.updated.to_rfc3339(),
        pinned: n.pinned,
        encrypted: n.encrypted,
        created: n.created.to_rfc3339(),
        body_html: None,
        deleted_at: n.deleted_at.map(|d| d.to_rfc3339()),
    }))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn update_note(
    state: State<'_, AppState>,
    id: String,
    title: String,
    body: String,
    notebook_id: Option<String>,
    pinned: Option<bool>,
    body_html: Option<String>,
    base_html: Option<String>,
    base_title: Option<String>,
) -> Result<NoteDto, String> {
    use chrono::Utc;
    use jotly_store::NoteRepo;

    let uuid = parse_id(&id)?;
    let nb_id = notebook_id.as_ref().and_then(|s| parse_id(s).ok());
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    let mut note = repo
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    if note.encrypted {
        return Err("note is encrypted; decrypt it before editing".into());
    }
    // A title the editor didn't touch must not undo a rename made on another
    // computer while the note was open.
    if base_title.as_deref() != Some(title.as_str())
        || base_title.as_deref() == Some(note.title.as_str())
    {
        note.title = title;
    }
    note.notebook_id = nb_id;
    let (mut ydoc, mut text) = body_storage(&body, body_html.as_deref());
    // The editor started from `base_html`. If the library changed since (a
    // shared notebook brought another computer's edit), merge both changes
    // instead of overwriting the other computer's text.
    let mut merged_html = None;
    if let (Some(base), Some(_)) = (base_html.as_deref(), body_html.as_deref()) {
        let raw = String::from_utf8(note.body_ydoc.clone()).unwrap_or_default();
        if looks_like_html(&raw) {
            let current = jotly_core::sanitize::sanitize(&raw);
            let base = jotly_core::sanitize::sanitize(base);
            if current != base {
                let ours = String::from_utf8(ydoc.clone()).unwrap_or_default();
                let merged = jotly_folder_sync::merge3(&base, &ours, &current);
                if merged != ours {
                    text = html_to_text(&merged);
                    ydoc = merged.clone().into_bytes();
                    merged_html = Some(merged);
                }
            }
        }
    }
    note.body_ydoc = ydoc;
    note.body_text = text;
    note.updated = Utc::now();
    if let Some(p) = pinned {
        note.pinned = p;
    }
    repo.update(&note).map_err(|e| e.to_string())?;
    crate::folder_sync::kick();
    Ok(NoteDto {
        id: note.id.to_string(),
        notebook_id: note.notebook_id.map(|i| i.to_string()),
        title: note.title,
        body_text: note.body_text,
        updated: note.updated.to_rfc3339(),
        pinned: note.pinned,
        encrypted: note.encrypted,
        created: note.created.to_rfc3339(),
        body_html: merged_html,
        deleted_at: note.deleted_at.map(|d| d.to_rfc3339()),
    })
}

#[tauri::command]
pub fn soft_delete_note(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::NoteRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    repo.soft_delete(uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn restore_note(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::NoteRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    repo.restore(uuid).map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn move_note(
    state: State<'_, AppState>,
    id: String,
    notebook_id: Option<String>,
) -> Result<NoteDto, String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use chrono::Utc;

    use jotly_store::NoteRepo;

    let uuid = parse_id(&id)?;
    let nb_id = notebook_id.as_ref().and_then(|s| parse_id(s).ok());
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    let mut note = repo
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    note.notebook_id = nb_id;
    note.updated = Utc::now();
    repo.update(&note).map_err(|e| e.to_string())?;
    Ok(NoteDto {
        id: note.id.to_string(),
        notebook_id: note.notebook_id.map(|i| i.to_string()),
        title: note.title,
        body_text: note.body_text.clone(),
        updated: note.updated.to_rfc3339(),
        pinned: note.pinned,
        encrypted: note.encrypted,
        created: note.created.to_rfc3339(),
        body_html: None,
        deleted_at: note.deleted_at.map(|d| d.to_rfc3339()),
    })
}

#[tauri::command]
pub fn set_note_tags(
    state: State<'_, AppState>,
    note_id: String,
    tag_ids: Vec<String>,
) -> Result<(), String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::NoteTagRepo;
    let uuid = parse_id(&note_id)?;
    let parsed_tags: Result<Vec<EntityId>, _> = tag_ids.iter().map(|s| parse_id(s)).collect();
    let tag_ids = parsed_tags.map_err(|e| e.to_string())?;
    let conn = open_db(&state)?;
    let repo = NoteTagRepo::new(&conn);
    repo.set_for_note(uuid, &tag_ids).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn search_notes(state: State<'_, AppState>, query: String) -> Result<Vec<SearchHit>, String> {
    use jotly_search::{build_sql_filters, parse, to_fts};
    use jotly_store::NoteRepo;

    let conn = open_db(&state)?;
    let _repo = NoteRepo::new(&conn);

    let pq = parse(&query).map_err(|e| e.to_string())?;
    let (fts_match, _fts_filters) = to_fts(&pq);
    let sql_filters = build_sql_filters(&pq);

    // Build the full query: FTS5 MATCH + SQL filters + ordering by updated DESC
    let mut sql = String::from(
        "SELECT n.id,n.notebook_id,n.title,n.body_ydoc,n.body_text,n.created,n.updated,n.pinned,n.encrypted,n.source_url,n.location,n.deleted_at
         FROM notes n JOIN notes_fts f ON f.rowid = n.rowid
         WHERE notes_fts MATCH ?1 AND n.deleted_at IS NULL"
    );
    for f in &sql_filters {
        sql.push_str(&format!(" AND {}", f));
    }
    sql.push_str(" ORDER BY n.updated DESC LIMIT 50");

    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let mut results = Vec::new();
    let rows = stmt
        .query_map(rusqlite::params![fts_match], |row| {
            let id_bytes: Vec<u8> = row
                .get(0)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            let id = EntityId::from_slice(&id_bytes)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                .to_string();
            let notebook_id = row
                .get::<_, Option<Vec<u8>>>(1)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                .map(|b| {
                    EntityId::from_slice(&b)
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                        .map(|u| u.to_string())
                })
                .transpose()?;
            Ok(NoteDto {
                id,
                notebook_id,
                title: row
                    .get(2)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                body_text: row
                    .get(4)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                updated: row
                    .get::<_, String>(6)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                pinned: row
                    .get::<_, i32>(7)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                    != 0,
                deleted_at: row
                    .get::<_, Option<String>>(11)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                encrypted: row
                    .get::<_, i32>(8)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                    != 0,
                created: row
                    .get::<_, String>(5)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                body_html: None,
            })
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        results.push(row.map_err(|e| e.to_string())?);
    }

    Ok(results
        .into_iter()
        .map(|n| SearchHit {
            id: n.id,
            title: n.title,
            score: 1.0,
        })
        .collect())
}

// ── Rich-text body helpers ────────────────────────────────────────────────

/// True when a stored body is HTML produced by the rich-text editor/importer.
pub(crate) fn looks_like_html(s: &str) -> bool {
    let t = s.trim_start();
    t.starts_with('<') && t.contains('>')
}

/// Escape text for safe inclusion in HTML.
pub(crate) fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Convert plain text to simple paragraph HTML.
pub(crate) fn text_to_html(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    s.split('\n')
        .map(|line| {
            if line.is_empty() {
                "<p></p>".to_string()
            } else {
                format!("<p>{}</p>", escape_html(line))
            }
        })
        .collect::<Vec<_>>()
        .join("")
}

/// Strip tags from HTML for search/preview text (block tags become newlines).
pub(crate) fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut tag = String::new();
    for c in html.chars() {
        if in_tag {
            if c == '>' {
                in_tag = false;
                let name = tag
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(
                    name.as_str(),
                    "p" | "br"
                        | "div"
                        | "li"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "tr"
                        | "blockquote"
                        | "pre"
                        | "hr"
                ) && !out.ends_with('\n')
                    && !out.is_empty()
                {
                    out.push('\n');
                }
                tag.clear();
            } else {
                tag.push(c);
            }
        } else if c == '<' {
            in_tag = true;
        } else {
            out.push(c);
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

/// Decide what to persist: (body_ydoc bytes, body_text). When the editor sends
/// HTML it is sanitized and stored; the plain text is used for FTS/preview.
fn body_storage(body: &str, body_html: Option<&str>) -> (Vec<u8>, String) {
    match body_html {
        Some(html) if !html.trim().is_empty() => {
            let clean = jotly_core::sanitize::sanitize(html);
            let text = if body.is_empty() {
                html_to_text(&clean)
            } else {
                body.to_string()
            };
            (clean.into_bytes(), text)
        }
        _ => (body.as_bytes().to_vec(), body.to_string()),
    }
}

#[derive(Debug, Serialize)]
pub struct NoteContent {
    pub id: String,
    pub html: String,
    pub encrypted: bool,
}

/// Rich-text content for the editor (sanitized HTML).
#[tauri::command]
pub fn get_note_content(state: State<'_, AppState>, id: String) -> Result<NoteContent, String> {
    use jotly_store::NoteRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let note = NoteRepo::new(&conn)
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    if note.encrypted {
        return Ok(NoteContent {
            id,
            html: String::new(),
            encrypted: true,
        });
    }
    let raw = String::from_utf8(note.body_ydoc.clone()).unwrap_or_default();
    let html = if looks_like_html(&raw) {
        jotly_core::sanitize::sanitize(&raw)
    } else {
        text_to_html(&note.body_text)
    };
    Ok(NoteContent {
        id,
        html,
        encrypted: false,
    })
}

/// Permanently delete a note that is in the trash.
#[tauri::command]
pub fn purge_note(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::NoteRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    NoteRepo::new(&conn)
        .hard_delete(uuid)
        .map_err(|e| e.to_string())
}

/// Permanently delete every note in the trash. Returns the number removed.
#[tauri::command]
pub fn empty_trash(state: State<'_, AppState>) -> Result<usize, String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::NoteRepo;
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    let trashed = repo.list_trashed().map_err(|e| e.to_string())?;
    let n = trashed.len();
    for note in trashed {
        repo.hard_delete(note.id).map_err(|e| e.to_string())?;
    }
    Ok(n)
}

#[derive(Debug, Serialize)]
pub struct NoteTagPair {
    pub note_id: String,
    pub tag_id: String,
}

/// Every note↔tag pair (used by the UI to filter by tag and show tag chips).
#[tauri::command]
pub fn list_note_tag_pairs(state: State<'_, AppState>) -> Result<Vec<NoteTagPair>, String> {
    let conn = open_db(&state)?;
    let mut stmt = conn
        .prepare("SELECT note_id, tag_id FROM note_tags")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            let n: Vec<u8> = row.get(0)?;
            let t: Vec<u8> = row.get(1)?;
            Ok((n, t))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        let (n, t) = r.map_err(|e| e.to_string())?;
        if let (Ok(n), Ok(t)) = (EntityId::from_slice(&n), EntityId::from_slice(&t)) {
            out.push(NoteTagPair {
                note_id: n.to_string(),
                tag_id: t.to_string(),
            });
        }
    }
    Ok(out)
}

/// Export one note to the user's Downloads/Jotly folder. `format` is one of
/// `md`, `html`, `enex`, `pdf`, `txt`. Returns the written file path.
#[tauri::command]
pub fn export_note_cmd(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    note_id: String,
    format: String,
) -> Result<String, String> {
    use jotly_store::NoteRepo;
    use tauri::Manager;
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let note = NoteRepo::new(&conn)
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    if note.encrypted {
        return Err("decrypt the note before exporting it".into());
    }
    let base = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .or_else(|_| app.path().home_dir().map(|h| h.join("Downloads")))
        .map_err(|e| e.to_string())?;
    let dir = base.join("Jotly");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String = note
        .title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .to_string();
    let stem = if safe.is_empty() {
        "Untitled".to_string()
    } else {
        safe
    };
    let path = dir.join(format!("{stem}.{format}"));
    match format.as_str() {
        "md" => {
            let opts = jotly_export::ExportOptions {
                include_attachments: false,
                embed_images: false,
                pdf_page_size: "A4".into(),
            };
            jotly_export::export_note_markdown(&note, &dir, &opts).map_err(|e| e.to_string())?;
            let md_name: String = note
                .title
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            return Ok(dir.join(format!("{md_name}.md")).display().to_string());
        }
        "html" => jotly_export::export_note_html(&note, &path).map_err(|e| e.to_string())?,
        "enex" => jotly_export::export_note_enex(&note, &path).map_err(|e| e.to_string())?,
        "pdf" => jotly_export::export_note_pdf(&note, &path).map_err(|e| e.to_string())?,
        "txt" => std::fs::write(&path, format!("{}\n\n{}", note.title, note.body_text))
            .map_err(|e| e.to_string())?,
        other => return Err(format!("unsupported export format: {other}")),
    }
    Ok(path.display().to_string())
}

/// Export the whole library to Downloads/Jotly as `json` (full backup) or
/// `enex` (all notes with tags). Returns the written file path.
#[tauri::command]
pub fn export_library_cmd(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    format: String,
) -> Result<String, String> {
    use jotly_store::{NoteRepo, NoteTagRepo, NotebookRepo, TagRepo};
    use tauri::Manager;
    let conn = open_db(&state)?;
    let notes: Vec<_> = NoteRepo::new(&conn)
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|n| !n.encrypted)
        .collect();
    let base = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .or_else(|_| app.path().home_dir().map(|h| h.join("Downloads")))
        .map_err(|e| e.to_string())?;
    let dir = base.join("Jotly");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    match format.as_str() {
        "json" => {
            let notebooks = NotebookRepo::new(&conn).list().map_err(|e| e.to_string())?;
            let tags = TagRepo::new(&conn).list().map_err(|e| e.to_string())?;
            let path = dir.join(format!("jotly-backup-{stamp}.json"));
            jotly_export::export_json_backup(&notes, &notebooks, &tags, &path)
                .map_err(|e| e.to_string())?;
            Ok(path.display().to_string())
        }
        "enex" => {
            let tags = TagRepo::new(&conn).list().map_err(|e| e.to_string())?;
            let names: std::collections::HashMap<EntityId, String> =
                tags.into_iter().map(|t| (t.id, t.name)).collect();
            let nt = NoteTagRepo::new(&conn);
            let mut by_note = std::collections::HashMap::new();
            for n in &notes {
                let ids = nt.tags_for_note(n.id).map_err(|e| e.to_string())?;
                by_note.insert(
                    n.id,
                    ids.iter()
                        .filter_map(|i| names.get(i).cloned())
                        .collect::<Vec<_>>(),
                );
            }
            let path = dir.join(format!("jotly-export-{stamp}.enex"));
            jotly_export::export_notes_enex(&notes, &by_note, &path).map_err(|e| e.to_string())?;
            Ok(path.display().to_string())
        }
        other => Err(format!("unsupported library export format: {other}")),
    }
}

// ── Note tags listing ─────────────────────────────────────────────────────

#[tauri::command]
pub fn get_note_tags(state: State<'_, AppState>, note_id: String) -> Result<Vec<TagDto>, String> {
    use jotly_store::{NoteTagRepo, TagRepo};
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let tag_repo = TagRepo::new(&conn);
    let note_tag_repo = NoteTagRepo::new(&conn);
    let ids = note_tag_repo
        .tags_for_note(uuid)
        .map_err(|e| e.to_string())?;
    let all_tags = tag_repo.list().map_err(|e| e.to_string())?;
    let id_set: std::collections::HashSet<EntityId> = ids.into_iter().collect();
    Ok(all_tags
        .into_iter()
        .filter(|t| id_set.contains(&t.id))
        .map(|t| TagDto {
            id: t.id.to_string(),
            name: t.name,
            parent_id: t.parent_id.map(|i| i.to_string()),
            color: t.color,
            updated: t.updated.to_rfc3339(),
            deleted_at: t.deleted_at.map(|d| d.to_rfc3339()),
        })
        .collect())
}

// ── Note links ────────────────────────────────────────────────────────────

#[tauri::command]
pub fn get_note_backlinks(
    state: State<'_, AppState>,
    note_id: String,
) -> Result<Vec<NoteDto>, String> {
    use jotly_store::{NoteLinkRepo, NoteRepo};
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let link_repo = NoteLinkRepo::new(&conn);
    let note_repo = NoteRepo::new(&conn);
    let ids = link_repo.backlinks_for(uuid).map_err(|e| e.to_string())?;
    let all_notes = note_repo.list().map_err(|e| e.to_string())?;
    let id_set: std::collections::HashSet<EntityId> = ids.into_iter().collect();
    Ok(all_notes
        .into_iter()
        .filter(|n| id_set.contains(&n.id))
        .map(|n| NoteDto {
            id: n.id.to_string(),
            notebook_id: n.notebook_id.map(|i| i.to_string()),
            title: n.title,
            body_text: n.body_text.clone(),
            updated: n.updated.to_rfc3339(),
            pinned: n.pinned,
            encrypted: n.encrypted,
            created: n.created.to_rfc3339(),
            body_html: None,
            deleted_at: n.deleted_at.map(|d| d.to_rfc3339()),
        })
        .collect())
}

// ── Saved searches ────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct SavedSearchDto {
    pub id: String,
    pub name: String,
    pub query: String,
    pub updated: String,
}

#[tauri::command]
pub fn list_saved_searches(state: State<'_, AppState>) -> Result<Vec<SavedSearchDto>, String> {
    use jotly_store::SavedSearchRepo;
    let conn = open_db(&state)?;
    let repo = SavedSearchRepo::new(&conn);
    let list = repo.list().map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|s| SavedSearchDto {
            id: s.id.to_string(),
            name: s.name,
            query: s.query,
            updated: s.updated.to_rfc3339(),
        })
        .collect())
}

#[tauri::command]
pub fn create_saved_search(
    state: State<'_, AppState>,
    name: String,
    query: String,
) -> Result<SavedSearchDto, String> {
    use chrono::Utc;
    use jotly_core::SavedSearch;
    use jotly_store::SavedSearchRepo;

    let now = Utc::now();
    let s = SavedSearch {
        id: EntityId::now_v7(),
        name,
        query,
        created: now,
        updated: now,
    };
    let conn = open_db(&state)?;
    let repo = SavedSearchRepo::new(&conn);
    repo.insert(&s).map_err(|e| e.to_string())?;
    Ok(SavedSearchDto {
        id: s.id.to_string(),
        name: s.name,
        query: s.query,
        updated: s.updated.to_rfc3339(),
    })
}

#[tauri::command]
pub fn delete_saved_search(state: State<'_, AppState>, id: String) -> Result<(), String> {
    use jotly_store::SavedSearchRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = SavedSearchRepo::new(&conn);
    repo.delete(uuid).map_err(|e| e.to_string())
}

// ── Structured search (filters UI + command palette) ─────────────────────

#[derive(Debug, serde::Deserialize)]
pub struct SearchFilters {
    pub text: Option<String>,
    pub notebook_id: Option<String>,
    pub tag_ids: Option<Vec<String>>,
    #[allow(dead_code)]
    pub include_deleted: Option<bool>,
}

#[derive(Debug, serde::Serialize)]
pub struct SearchResponse {
    pub hits: Vec<SearchHit>,
    pub query: String,
    pub total: i32,
}

#[tauri::command]
pub fn search_with_filters(
    state: State<'_, AppState>,
    filters: SearchFilters,
) -> Result<SearchResponse, String> {
    use jotly_search::{build_sql_filters, parse, to_fts};
    use jotly_store::NoteRepo;

    let mut text = filters.text.unwrap_or_default();
    if let Some(nb) = &filters.notebook_id {
        text.push_str(&format!(" notebook:{}", nb));
    }
    for tag in filters.tag_ids.unwrap_or_default() {
        text.push_str(&format!(" tag:{}", tag));
    }

    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    let pq = parse(&text).map_err(|e| e.to_string())?;
    let (fts_match, _) = to_fts(&pq);
    let _sql_filters = build_sql_filters(&pq);

    let results = repo.search(&fts_match, 50).map_err(|e| e.to_string())?;
    let hits: Vec<SearchHit> = results
        .into_iter()
        .map(|n| SearchHit {
            id: n.id.to_string(),
            title: n.title,
            score: 1.0,
        })
        .collect();
    let total = hits.len() as i32;
    Ok(SearchResponse {
        hits,
        query: text,
        total,
    })
}

// ── Attachments ───────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct AttachmentDto {
    pub id: String,
    pub note_id: Option<String>,
    pub hash: String,
    pub mime: String,
    pub size: u64,
    pub filename: String,
    pub ocr_status: String,
    pub ocr_text: Option<String>,
    pub created: String,
}

fn blob_store(state: &State<'_, AppState>) -> Result<jotly_store::BlobStore, String> {
    let db = state.db_path().map_err(|e| e.to_string())?;
    let root = db
        .parent()
        .map(|p| p.join("blobs-root"))
        .unwrap_or_else(|| std::path::PathBuf::from("blobs-root"));
    jotly_store::BlobStore::new(root).map_err(|e| e.to_string())
}

fn to_attachment_dto(a: jotly_core::Attachment) -> AttachmentDto {
    let ocr_status = match a.ocr_status {
        jotly_core::OcrStatus::Pending => "pending",
        jotly_core::OcrStatus::Indexed => "indexed",
        jotly_core::OcrStatus::Failed => "failed",
        jotly_core::OcrStatus::Skipped => "skipped",
    };
    AttachmentDto {
        id: a.id.to_string(),
        note_id: a.note_id.map(|i| i.to_string()),
        hash: a.hash,
        mime: a.mime,
        size: a.size,
        filename: a.filename,
        ocr_status: ocr_status.to_string(),
        ocr_text: a.ocr_text,
        created: a.created.to_rfc3339(),
    }
}

/// Store an attachment's bytes (content-addressed) and record its metadata.
#[tauri::command]
pub fn add_attachment(
    state: State<'_, AppState>,
    note_id: Option<String>,
    filename: String,
    mime: String,
    bytes: Vec<u8>,
) -> Result<AttachmentDto, String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use chrono::Utc;
    use jotly_core::Attachment;
    use jotly_store::AttachmentRepo;

    let store = blob_store(&state)?;
    let stored = store.put_bytes(&bytes).map_err(|e| e.to_string())?;

    let note_uuid = match note_id {
        Some(s) => Some(parse_id(&s)?),
        None => None,
    };
    // Image/PDF attachments start pending OCR; other types are skipped.
    let is_indexable = mime.starts_with("image/") || mime == "application/pdf";
    let status = if is_indexable {
        jotly_core::OcrStatus::Pending
    } else {
        jotly_core::OcrStatus::Skipped
    };

    let att = Attachment {
        id: EntityId::now_v7(),
        note_id: note_uuid,
        hash: stored.hash,
        mime,
        size: stored.size,
        filename,
        ocr_text: None,
        ocr_status: status,
        created: Utc::now(),
    };
    let conn = open_db(&state)?;
    let repo = AttachmentRepo::new(&conn);
    repo.insert(&att).map_err(|e| e.to_string())?;
    Ok(to_attachment_dto(att))
}

#[tauri::command]
pub fn list_attachments(
    state: State<'_, AppState>,
    note_id: String,
) -> Result<Vec<AttachmentDto>, String> {
    use jotly_store::AttachmentRepo;
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let repo = AttachmentRepo::new(&conn);
    let list = repo.list_for_note(uuid).map_err(|e| e.to_string())?;
    Ok(list.into_iter().map(to_attachment_dto).collect())
}

/// Extract text from a PDF attachment and store it as its OCR text.
#[tauri::command]
pub fn extract_pdf_text_cmd(
    state: State<'_, AppState>,
    attachment_id: String,
) -> Result<String, String> {
    use jotly_store::AttachmentRepo;
    let uuid = parse_id(&attachment_id)?;
    let store = blob_store(&state)?;
    let conn = open_db(&state)?;
    let repo = AttachmentRepo::new(&conn);
    let all = repo.list_all().map_err(|e| e.to_string())?;
    let att = all
        .into_iter()
        .find(|a| a.id == uuid)
        .ok_or_else(|| "attachment not found".to_string())?;
    let path = store.path_for(&att.hash).map_err(|e| e.to_string())?;
    let text = jotly_ocr::extract_pdf_text(&path).map_err(|e| e.to_string())?;
    let normalized = jotly_ocr::normalize_text(&text);
    repo.set_ocr(uuid, jotly_core::OcrStatus::Indexed, Some(&normalized))
        .map_err(|e| e.to_string())?;
    Ok(normalized)
}

/// Run OCR on all pending attachments using the platform engine (falls back to
/// the deterministic mock engine when no native engine is compiled).
#[tauri::command]
pub fn run_pending_ocr(state: State<'_, AppState>) -> Result<Vec<AttachmentDto>, String> {
    use jotly_store::AttachmentRepo;
    let store = blob_store(&state)?;
    let conn = open_db(&state)?;
    let repo = AttachmentRepo::new(&conn);
    let pending = repo.pending_ocr().map_err(|e| e.to_string())?;
    if pending.is_empty() {
        return Ok(vec![]);
    }

    // Choose engine: native platform engine when available, otherwise mock.
    let engine: Box<dyn jotly_ocr::OcrEngine> = platform_ocr_engine();
    let (queue, rx) = jotly_ocr::OcrQueue::new(engine, 32);
    let mut queued = 0;
    for att in &pending {
        let path = match store.path_for(&att.hash) {
            Ok(p) => p,
            Err(_) => continue,
        };
        if queue.enqueue(jotly_ocr::OcrJob::new(att.id, path)) {
            queued += 1;
        }
    }
    let mut done = Vec::new();
    for _ in 0..queued {
        match rx.recv_timeout(std::time::Duration::from_secs(10)) {
            Ok(job) => {
                let text = job
                    .result
                    .as_ref()
                    .map(|r| jotly_ocr::normalize_text(&r.text));
                let status = match job.status {
                    jotly_ocr::OcrJobStatus::Completed => jotly_core::OcrStatus::Indexed,
                    _ => jotly_core::OcrStatus::Failed,
                };
                repo.set_ocr(job.attachment_id, status, text.as_deref())
                    .map_err(|e| e.to_string())?;
            }
            Err(_) => break,
        }
    }
    // Return refreshed list.
    let refreshed = repo.list_all().map_err(|e| e.to_string())?;
    for att in refreshed {
        done.push(to_attachment_dto(att));
    }
    Ok(done)
}

/// Select the OCR engine for this build.
fn platform_ocr_engine() -> Box<dyn jotly_ocr::OcrEngine> {
    // Native macOS Vision / Windows.Media.Ocr adapters are selected here at
    // packaging time. Until those bindings are compiled into the build we use
    // the deterministic mock engine so the pipeline is exercised end-to-end.
    Box::new(jotly_ocr::MockOcrEngine)
}

/// Search OCR text across attachments (returns notes whose attachments match).
#[tauri::command]
pub fn search_attachment_text(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<AttachmentDto>, String> {
    use jotly_store::AttachmentRepo;
    if query.trim().is_empty() {
        return Ok(vec![]);
    }
    let conn = open_db(&state)?;
    let repo = AttachmentRepo::new(&conn);
    let ids = repo.search_ocr(&query).map_err(|e| e.to_string())?;
    let all = repo.list_all().map_err(|e| e.to_string())?;
    let id_set: std::collections::HashSet<EntityId> =
        ids.into_iter().map(|(id, _, _)| id).collect();
    Ok(all
        .into_iter()
        .filter(|a| id_set.contains(&a.id))
        .map(to_attachment_dto)
        .collect())
}

#[tauri::command]
pub fn library_size(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    use jotly_store::AttachmentRepo;
    let conn = open_db(&state)?;
    let repo = AttachmentRepo::new(&conn);
    let meta = repo.total_size().map_err(|e| e.to_string())?;
    let store = blob_store(&state)?;
    let blobs = store.total_size().map_err(|e| e.to_string())?;
    Ok(serde_json::json!({ "attachmentsDbBytes": meta, "blobStoreBytes": blobs }))
}

// ── Tasks ─────────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct TaskDto {
    pub id: String,
    pub note_id: Option<String>,
    pub title: String,
    pub done: bool,
    pub due_at: Option<String>,
    pub remind_at: Option<String>,
    pub repeat_rule: Option<String>,
    pub priority: String,
    pub assignee: Option<String>,
    pub created: String,
    pub updated: String,
}

fn to_task_dto(t: jotly_core::Task) -> TaskDto {
    let priority = match t.priority {
        jotly_core::TaskPriority::Low => "low",
        jotly_core::TaskPriority::Normal => "normal",
        jotly_core::TaskPriority::High => "high",
    };
    TaskDto {
        id: t.id.to_string(),
        note_id: t.note_id.map(|i| i.to_string()),
        title: t.title,
        done: t.done,
        due_at: t.due_at.map(|d| d.to_rfc3339()),
        remind_at: t.remind_at.map(|d| d.to_rfc3339()),
        repeat_rule: t.repeat_rule,
        priority: priority.to_string(),
        assignee: t.assignee,
        created: t.created.to_rfc3339(),
        updated: t.updated.to_rfc3339(),
    }
}

#[tauri::command]
pub fn create_task(
    state: State<'_, AppState>,
    title: String,
    note_id: Option<String>,
    due_at: Option<String>,
    priority: Option<String>,
    repeat_rule: Option<String>,
) -> Result<TaskDto, String> {
    use chrono::{DateTime, Utc};
    use jotly_core::{Task, TaskPriority};
    use jotly_store::TaskRepo;

    let now = Utc::now();
    let due = due_at
        .as_ref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc));
    let pri = match priority.as_deref() {
        Some("low") => TaskPriority::Low,
        Some("high") => TaskPriority::High,
        _ => TaskPriority::Normal,
    };
    let task = Task {
        id: EntityId::now_v7(),
        note_id: note_id.as_ref().and_then(|s| parse_id(s).ok()),
        title,
        done: false,
        due_at: due,
        remind_at: due,
        repeat_rule,
        priority: pri,
        assignee: None,
        created: now,
        updated: now,
        deleted_at: None,
    };
    let conn = open_db(&state)?;
    let repo = TaskRepo::new(&conn);
    repo.insert(&task).map_err(|e| e.to_string())?;
    Ok(to_task_dto(task))
}

#[tauri::command]
pub fn list_tasks(state: State<'_, AppState>) -> Result<Vec<TaskDto>, String> {
    use jotly_store::TaskRepo;
    let conn = open_db(&state)?;
    let repo = TaskRepo::new(&conn);
    Ok(repo
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(to_task_dto)
        .collect())
}

#[tauri::command]
pub fn list_tasks_bucket(
    state: State<'_, AppState>,
    bucket: String,
) -> Result<Vec<TaskDto>, String> {
    use jotly_store::TaskRepo;
    let conn = open_db(&state)?;
    let repo = TaskRepo::new(&conn);
    Ok(repo
        .list_bucket(&bucket)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(to_task_dto)
        .collect())
}

#[tauri::command]
pub fn toggle_task(state: State<'_, AppState>, id: String, done: bool) -> Result<(), String> {
    use jotly_store::TaskRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    TaskRepo::new(&conn)
        .toggle_done(uuid, done)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_task(state: State<'_, AppState>, id: String) -> Result<(), String> {
    use jotly_store::TaskRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    TaskRepo::new(&conn)
        .soft_delete(uuid)
        .map_err(|e| e.to_string())
}

// ── Reminders ─────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct ReminderDto {
    pub id: String,
    pub target_type: String,
    pub target_id: String,
    pub fire_at: String,
    pub fired: bool,
}

#[tauri::command]
pub fn create_reminder(
    state: State<'_, AppState>,
    target_id: String,
    target_type: String,
    fire_at: String,
) -> Result<ReminderDto, String> {
    use chrono::{DateTime, Utc};
    use jotly_core::{Reminder, ReminderTarget};
    use jotly_store::ReminderRepo;

    let fire = DateTime::parse_from_rfc3339(&fire_at)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);
    let tt = if target_type == "task" {
        ReminderTarget::Task
    } else {
        ReminderTarget::Note
    };
    let r = Reminder {
        id: EntityId::now_v7(),
        target_type: tt,
        target_id: parse_id(&target_id)?,
        fire_at: fire,
        fired: false,
        snoozed_until: None,
    };
    let conn = open_db(&state)?;
    ReminderRepo::new(&conn)
        .insert(&r)
        .map_err(|e| e.to_string())?;
    Ok(ReminderDto {
        id: r.id.to_string(),
        target_type,
        target_id: r.target_id.to_string(),
        fire_at: r.fire_at.to_rfc3339(),
        fired: false,
    })
}

#[tauri::command]
pub fn list_reminders(state: State<'_, AppState>) -> Result<Vec<ReminderDto>, String> {
    use jotly_store::ReminderRepo;
    let conn = open_db(&state)?;
    let list = ReminderRepo::new(&conn).list().map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|r| ReminderDto {
            id: r.id.to_string(),
            target_type: match r.target_type {
                jotly_core::ReminderTarget::Task => "task",
                jotly_core::ReminderTarget::Note => "note",
            }
            .to_string(),
            target_id: r.target_id.to_string(),
            fire_at: r.fire_at.to_rfc3339(),
            fired: r.fired,
        })
        .collect())
}

/// Return the reminders due right now (used by the scheduler / tests).
#[tauri::command]
pub fn due_reminders(state: State<'_, AppState>) -> Result<Vec<ReminderDto>, String> {
    use jotly_store::ReminderRepo;
    let conn = open_db(&state)?;
    let now = chrono::Utc::now();
    let list = ReminderRepo::new(&conn)
        .due_now(now)
        .map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|r| ReminderDto {
            id: r.id.to_string(),
            target_type: match r.target_type {
                jotly_core::ReminderTarget::Task => "task",
                jotly_core::ReminderTarget::Note => "note",
            }
            .to_string(),
            target_id: r.target_id.to_string(),
            fire_at: r.fire_at.to_rfc3339(),
            fired: r.fired,
        })
        .collect())
}

#[tauri::command]
pub fn mark_reminder_fired(state: State<'_, AppState>, id: String) -> Result<(), String> {
    use jotly_store::ReminderRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    ReminderRepo::new(&conn)
        .mark_fired(uuid)
        .map_err(|e| e.to_string())
}

// ── Templates ─────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct TemplateDto {
    pub id: String,
    pub name: String,
    pub body: String,
    pub variables: Vec<String>,
    pub builtin: bool,
    pub updated: String,
}

fn to_template_dto(t: jotly_core::Template) -> TemplateDto {
    TemplateDto {
        id: t.id.to_string(),
        name: t.name,
        body: t.body,
        variables: t.variables,
        builtin: t.builtin,
        updated: t.updated.to_rfc3339(),
    }
}

#[tauri::command]
pub fn list_templates(state: State<'_, AppState>) -> Result<Vec<TemplateDto>, String> {
    use jotly_store::TemplateRepo;
    let conn = open_db(&state)?;
    let repo = TemplateRepo::new(&conn);
    repo.seed_builtins().map_err(|e| e.to_string())?;
    Ok(repo
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(to_template_dto)
        .collect())
}

#[tauri::command]
pub fn save_note_as_template(
    state: State<'_, AppState>,
    note_id: String,
    name: String,
) -> Result<TemplateDto, String> {
    use chrono::Utc;
    use jotly_core::{extract_wikilinks, Template};
    use jotly_store::{NoteRepo, TemplateRepo};

    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let note = NoteRepo::new(&conn)
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    if note.encrypted {
        return Err("Decrypt the note before saving it as a template".into());
    }
    // Keep formatting: templates are stored as Markdown.
    let html = String::from_utf8_lossy(&note.body_ydoc).to_string();
    let body_md = if html.trim().is_empty() {
        note.body_text.clone()
    } else {
        jotly_export::html_to_markdown(&html)
    };
    let mut vars = Vec::new();
    for v in ["date", "time", "title", "cursor"] {
        if body_md.contains(&format!("{{{{{}}}}}", v)) {
            vars.push(v.to_string());
        }
    }
    let _ = extract_wikilinks(&body_md);
    let now = Utc::now();
    let t = Template {
        id: EntityId::now_v7(),
        name,
        body: format!("# {{{{title}}}}\n\n{}", body_md),
        variables: vars,
        builtin: false,
        created: now,
        updated: now,
    };
    TemplateRepo::new(&conn)
        .insert(&t)
        .map_err(|e| e.to_string())?;
    Ok(to_template_dto(t))
}

/// Delete a template you saved. Built-in templates can't be deleted.
#[tauri::command]
pub fn delete_template(state: State<'_, AppState>, id: String) -> Result<(), String> {
    use jotly_store::TemplateRepo;
    let uuid = parse_id(&id)?;
    let conn = open_db(&state)?;
    let repo = TemplateRepo::new(&conn);
    let t = repo
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|t| t.id == uuid)
        .ok_or("Template not found")?;
    if t.builtin {
        return Err("Built-in templates can't be deleted".into());
    }
    repo.delete(uuid).map_err(|e| e.to_string())
}

/// Render a template body with variables substituted.
#[tauri::command]
pub fn render_template(
    _template_id: String,
    title: String,
    body: Option<String>,
) -> Result<String, String> {
    let now = chrono::Local::now();
    let src = body.unwrap_or_default();
    Ok(jotly_core::template::render(&src, &title, now))
}

// ── Note links ────────────────────────────────────────────────────────────

#[tauri::command]
pub fn sync_note_links(state: State<'_, AppState>, note_id: String) -> Result<Vec<String>, String> {
    use jotly_core::extract_wikilinks;
    use jotly_store::{NoteLinkRepo, NoteRepo};
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let note_repo = NoteRepo::new(&conn);
    let link_repo = NoteLinkRepo::new(&conn);
    let note = note_repo
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    let targets = extract_wikilinks(&note.body_text);
    let all = note_repo.list().map_err(|e| e.to_string())?;
    let mut linked = Vec::new();
    for target in targets {
        if let Some(other) = all.iter().find(|n| n.title == target && n.id != uuid) {
            link_repo.add(uuid, other.id).map_err(|e| e.to_string())?;
            linked.push(other.id.to_string());
        }
    }
    Ok(linked)
}

// ── Version history ───────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct VersionDto {
    pub id: String,
    pub note_id: String,
    pub snapshot_len: usize,
    pub created: String,
    pub author: Option<String>,
}

#[tauri::command]
pub fn list_note_versions(
    state: State<'_, AppState>,
    note_id: String,
) -> Result<Vec<VersionDto>, String> {
    use jotly_store::NoteVersionRepo;
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let list = NoteVersionRepo::new(&conn)
        .list_for_note(uuid)
        .map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|v| VersionDto {
            id: v.id.to_string(),
            note_id: v.note_id.to_string(),
            snapshot_len: v.snapshot.len(),
            created: v.created.to_rfc3339(),
            author: v.author,
        })
        .collect())
}

/// Snapshot the current note body into history (called on significant edits).
#[tauri::command]
pub fn snapshot_note(
    state: State<'_, AppState>,
    note_id: String,
    author: Option<String>,
) -> Result<VersionDto, String> {
    use jotly_core::NoteVersion;
    use jotly_store::{NoteRepo, NoteVersionRepo};
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let note = NoteRepo::new(&conn)
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    if note.encrypted {
        return Err("Encrypted notes do not keep version history".into());
    }
    let v = NoteVersion {
        id: EntityId::now_v7(),
        note_id: uuid,
        snapshot: note.body_ydoc.clone(),
        created: chrono::Utc::now(),
        author,
    };
    let repo = NoteVersionRepo::new(&conn);
    repo.insert(&v).map_err(|e| e.to_string())?;
    // Thin to newest 50 per note.
    repo.prune(uuid, 50).map_err(|e| e.to_string())?;
    Ok(VersionDto {
        id: v.id.to_string(),
        note_id: uuid.to_string(),
        snapshot_len: v.snapshot.len(),
        created: v.created.to_rfc3339(),
        author: v.author,
    })
}

/// Restore a note body from a snapshot (the current body is snapshotted first).
#[tauri::command]
pub fn restore_note_version(state: State<'_, AppState>, version_id: String) -> Result<(), String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_core::NoteVersion;
    use jotly_store::{NoteRepo, NoteVersionRepo};
    let vid = parse_id(&version_id)?;
    let conn = open_db(&state)?;
    let v = NoteVersionRepo::new(&conn)
        .get(vid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "version not found".to_string())?;
    let note_repo = NoteRepo::new(&conn);
    let mut note = note_repo
        .get(v.note_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    // snapshot current before overwriting
    let _ = NoteVersionRepo::new(&conn).insert(&NoteVersion {
        id: EntityId::now_v7(),
        note_id: note.id,
        snapshot: note.body_ydoc.clone(),
        created: chrono::Utc::now(),
        author: Some("pre-restore".into()),
    });
    note.body_ydoc = v.snapshot.clone();
    let raw = String::from_utf8_lossy(&v.snapshot).to_string();
    note.body_text = if looks_like_html(&raw) {
        html_to_text(&raw)
    } else {
        raw
    };
    note.updated = chrono::Utc::now();
    note_repo.update(&note).map_err(|e| e.to_string())
}

// ── Import / export ───────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct ImportSummary {
    pub notes: usize,
    pub tags: usize,
    pub attachments: usize,
    pub warnings: Vec<String>,
}

/// Import an `.enex` file, persisting notes, tags (merged by name with
/// existing tags) and attachment bytes. When `notebook_name` is given, the
/// notes go into that notebook (created if it does not exist).
#[tauri::command]
pub fn import_enex_cmd(
    state: State<'_, AppState>,
    xml: String,
    notebook_name: Option<String>,
) -> Result<ImportSummary, String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::{AttachmentRepo, NoteRepo, NoteTagRepo, NotebookRepo, TagRepo};
    let mut result = jotly_import::import_enex(&xml).map_err(|e| e.to_string())?;
    let conn = open_db(&state)?;
    let note_repo = NoteRepo::new(&conn);
    let tag_repo = TagRepo::new(&conn);
    let nt_repo = NoteTagRepo::new(&conn);

    // Target notebook.
    let nb_id = match notebook_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
    {
        Some(name) => {
            let nb_repo = NotebookRepo::new(&conn);
            let existing = nb_repo
                .list()
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|n| n.name.eq_ignore_ascii_case(&name) && n.deleted_at.is_none());
            match existing {
                Some(nb) => Some(nb.id),
                None => {
                    let now = chrono::Utc::now();
                    let nb = jotly_core::Notebook {
                        id: EntityId::now_v7(),
                        name,
                        stack: None,
                        parent_id: None,
                        color: None,
                        created: now,
                        updated: now,
                        deleted_at: None,
                    };
                    nb_repo.insert(&nb).map_err(|e| e.to_string())?;
                    Some(nb.id)
                }
            }
        }
        None => None,
    };

    // Merge tags with existing ones by (case-insensitive) name.
    let existing: std::collections::HashMap<String, EntityId> = tag_repo
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|t| t.deleted_at.is_none())
        .map(|t| (t.name.to_lowercase(), t.id))
        .collect();
    let mut remap: std::collections::HashMap<EntityId, EntityId> = std::collections::HashMap::new();
    let mut new_tags = 0usize;
    for t in &result.tags {
        if let Some(id) = existing.get(&t.name.to_lowercase()) {
            remap.insert(t.id, *id);
        } else {
            tag_repo.insert(t).map_err(|e| e.to_string())?;
            new_tags += 1;
        }
    }
    for n in result.notes.iter_mut() {
        if nb_id.is_some() {
            n.notebook_id = nb_id;
        }
        note_repo.insert(n).map_err(|e| e.to_string())?;
    }
    for nt in &result.note_tags {
        let tag_id = remap.get(&nt.tag_id).copied().unwrap_or(nt.tag_id);
        nt_repo.add(nt.note_id, tag_id).map_err(|e| e.to_string())?;
    }

    // Attachments: write bytes to the blob store, then record them.
    let mut saved = 0usize;
    if !result.attachments.is_empty() {
        let store = blob_store(&state)?;
        let att_repo = AttachmentRepo::new(&conn);
        for (i, att) in result.attachments.iter_mut().enumerate() {
            let bytes = result.attachment_bytes.get(i).cloned().unwrap_or_default();
            if bytes.is_empty() {
                result.warnings.push(format!(
                    "attachment '{}' had no data and was skipped",
                    att.filename
                ));
                continue;
            }
            let stored = store.put_bytes(&bytes).map_err(|e| e.to_string())?;
            att.hash = stored.hash;
            att.size = stored.size;
            let indexable = att.mime.starts_with("image/") || att.mime == "application/pdf";
            att.ocr_status = if indexable {
                jotly_core::OcrStatus::Pending
            } else {
                jotly_core::OcrStatus::Skipped
            };
            att_repo.insert(att).map_err(|e| e.to_string())?;
            saved += 1;
        }
    }
    Ok(ImportSummary {
        notes: result.notes.len(),
        tags: new_tags,
        attachments: saved,
        warnings: result.warnings,
    })
}

/// Export a note to Markdown (returns the written path).
#[tauri::command]
pub fn export_note_markdown_cmd(
    state: State<'_, AppState>,
    note_id: String,
    output_dir: String,
) -> Result<String, String> {
    use jotly_store::NoteRepo;
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let note = NoteRepo::new(&conn)
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    let opts = jotly_export::ExportOptions {
        include_attachments: true,
        embed_images: false,
        pdf_page_size: "A4".into(),
    };
    let dir = std::path::PathBuf::from(output_dir);
    jotly_export::export_note_markdown(&note, &dir, &opts).map_err(|e| e.to_string())?;
    Ok(dir.display().to_string())
}

/// Export the whole library to a JSON backup file.
#[tauri::command]
pub fn export_json_backup_cmd(
    state: State<'_, AppState>,
    output_path: String,
) -> Result<String, String> {
    use jotly_store::{NoteRepo, NotebookRepo, TagRepo};
    let conn = open_db(&state)?;
    let notes = NoteRepo::new(&conn).list().map_err(|e| e.to_string())?;
    let notebooks = NotebookRepo::new(&conn).list().map_err(|e| e.to_string())?;
    let tags = TagRepo::new(&conn).list().map_err(|e| e.to_string())?;
    let path = std::path::PathBuf::from(&output_path);
    jotly_export::export_json_backup(&notes, &notebooks, &tags, &path)
        .map_err(|e| e.to_string())?;
    Ok(output_path)
}

// ── Backups ───────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct BackupDto {
    pub path: String,
    pub created_at: String,
    pub size: u64,
}

fn backup_dir(state: &State<'_, AppState>) -> Result<std::path::PathBuf, String> {
    let db = state.db_path().map_err(|e| e.to_string())?;
    Ok(db
        .parent()
        .map(|p| p.join("backups"))
        .unwrap_or_else(|| std::path::PathBuf::from("backups")))
}

#[tauri::command]
pub fn create_backup_cmd(state: State<'_, AppState>) -> Result<BackupDto, String> {
    let conn = open_db(&state)?;
    let dir = backup_dir(&state)?;
    let b = jotly_store::create_backup(&conn, &dir).map_err(|e| e.to_string())?;
    // Retention: keep 7 newest.
    let _ = jotly_store::prune_backups(&dir, 7);
    Ok(BackupDto {
        path: b.path.display().to_string(),
        created_at: b.created_at,
        size: b.size,
    })
}

#[tauri::command]
pub fn list_backups_cmd(state: State<'_, AppState>) -> Result<Vec<BackupDto>, String> {
    let dir = backup_dir(&state)?;
    let list = jotly_store::list_backups(&dir).map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|b| BackupDto {
            path: b.path.display().to_string(),
            created_at: b.created_at,
            size: b.size,
        })
        .collect())
}

#[tauri::command]
pub fn logical_db_hash(state: State<'_, AppState>) -> Result<String, String> {
    let conn = open_db(&state)?;
    jotly_store::logical_content_hash(&conn).map_err(|e| e.to_string())
}

// ── Security: session / per-note encryption ───────────────────────────────

#[derive(Debug, Serialize)]
pub struct LockStatus {
    /// True when the UI should show the lock screen (app lock enabled and no session key).
    pub locked: bool,
    pub auto_lock_secs: u64,
    /// A library passphrase has been set (needed for encrypted notes).
    pub has_passphrase: bool,
    /// The session key is in memory (encrypted notes can be opened).
    pub unlocked: bool,
    /// Lock the whole app at startup and after inactivity.
    pub app_lock: bool,
}

fn library_file(state: &State<'_, AppState>, name: &str) -> Result<std::path::PathBuf, String> {
    let db = state.db_path().map_err(|e| e.to_string())?;
    db.parent()
        .map(|p| p.join(name))
        .ok_or_else(|| "no data dir".to_string())
}

const VERIFIER_PLAINTEXT: &str = "jotly-passphrase-verifier-v1";

fn lock_status(state: &State<'_, AppState>) -> LockStatus {
    let has_passphrase = library_file(state, "library.salt")
        .map(|p| p.exists())
        .unwrap_or(false);
    let app_lock = has_passphrase
        && library_file(state, "library.applock")
            .map(|p| p.exists())
            .unwrap_or(false);
    let saved_secs = library_file(state, "library.autolock")
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse::<u64>().ok());
    let mut inner = state.inner.lock().unwrap();
    if let Some(secs) = saved_secs {
        inner.session.auto_lock_secs = secs;
    }
    let unlocked = inner.session.unlocked && inner.session.key.is_some();
    LockStatus {
        locked: app_lock && !unlocked,
        auto_lock_secs: inner.session.auto_lock_secs,
        has_passphrase,
        unlocked,
        app_lock,
    }
}

/// Unlock with the library passphrase (Argon2id). On first use this *sets* the
/// passphrase: a random salt and an encrypted verifier are stored next to the DB
/// so a wrong passphrase is rejected later instead of producing a useless key.
#[tauri::command]
pub fn unlock_library(
    state: State<'_, AppState>,
    passphrase: String,
) -> Result<LockStatus, String> {
    use jotly_crypto::{
        decrypt_note, derive_master_key, encrypt_note, generate_salt, payload_from_bytes,
        payload_to_bytes,
    };

    let salt_path = library_file(&state, "library.salt")?;
    let verify_path = library_file(&state, "library.verify")?;
    let first_time = !salt_path.exists();
    if first_time && passphrase.chars().count() < 6 {
        return Err("Choose a passphrase of at least 6 characters".into());
    }
    let salt: Vec<u8> = if first_time {
        generate_salt().to_vec()
    } else {
        std::fs::read(&salt_path).map_err(|e| e.to_string())?
    };
    let key = derive_master_key(&passphrase, &salt).map_err(|e| e.to_string())?;
    if verify_path.exists() {
        let bytes = std::fs::read(&verify_path).map_err(|e| e.to_string())?;
        let payload = payload_from_bytes(&bytes).map_err(|e| e.to_string())?;
        match decrypt_note(key.as_bytes(), &payload) {
            Ok(t) if t == VERIFIER_PLAINTEXT => {}
            _ => return Err("Wrong passphrase".into()),
        }
    } else {
        // First use (or a library from an older build without a verifier).
        if first_time {
            std::fs::write(&salt_path, &salt).map_err(|e| e.to_string())?;
        }
        let payload =
            encrypt_note(key.as_bytes(), VERIFIER_PLAINTEXT).map_err(|e| e.to_string())?;
        std::fs::write(
            &verify_path,
            payload_to_bytes(&payload).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    {
        let mut inner = state.inner.lock().unwrap();
        inner.session.unlocked = true;
        inner.session.key = Some(key);
        inner.session.salt = Some(salt);
        inner.session.last_activity = Some(std::time::Instant::now());
    }
    Ok(lock_status(&state))
}

#[tauri::command]
pub fn lock_library(state: State<'_, AppState>) -> Result<LockStatus, String> {
    {
        let mut inner = state.inner.lock().unwrap();
        inner.session.unlocked = false;
        inner.session.key = None; // zeroized on drop
    }
    Ok(lock_status(&state))
}

#[tauri::command]
pub fn is_locked(state: State<'_, AppState>) -> LockStatus {
    lock_status(&state)
}

/// Turn the startup/inactivity app lock on or off (requires a passphrase).
#[tauri::command]
pub fn set_app_lock(state: State<'_, AppState>, enabled: bool) -> Result<LockStatus, String> {
    let path = library_file(&state, "library.applock")?;
    if enabled {
        if !library_file(&state, "library.salt")?.exists() {
            return Err("Set a library passphrase first".into());
        }
        std::fs::write(&path, b"1").map_err(|e| e.to_string())?;
    } else if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(lock_status(&state))
}

#[tauri::command]
pub fn touch_activity(state: State<'_, AppState>) {
    state.touch();
}

#[tauri::command]
pub fn check_auto_lock(state: State<'_, AppState>) -> LockStatus {
    state.auto_lock_if_idle();
    lock_status(&state)
}

#[tauri::command]
pub fn set_auto_lock(state: State<'_, AppState>, secs: u64) -> Result<(), String> {
    state.inner.lock().unwrap().session.auto_lock_secs = secs;
    std::fs::write(library_file(&state, "library.autolock")?, secs.to_string())
        .map_err(|e| e.to_string())
}

/// Encrypt a note's body with the session key. The plaintext body is removed
/// from the row so it is not searchable or visible in the DB file.
#[tauri::command]
pub fn encrypt_note_cmd(state: State<'_, AppState>, note_id: String) -> Result<(), String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_crypto::{encrypt_note, payload_to_bytes};
    use jotly_store::NoteRepo;

    let key = state
        .session_key_bytes()
        .ok_or_else(|| "library locked".to_string())?;
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    let mut note = repo
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    if note.encrypted {
        return Ok(()); // already encrypted
    }
    // Encrypt the rich body (sanitized HTML) so formatting survives a round trip.
    let raw = String::from_utf8(note.body_ydoc.clone()).unwrap_or_default();
    let html = if looks_like_html(&raw) {
        raw
    } else {
        text_to_html(&note.body_text)
    };
    let payload = encrypt_note(&key, &html).map_err(|e| e.to_string())?;
    let bytes = payload_to_bytes(&payload).map_err(|e| e.to_string())?;
    note.body_ydoc = bytes;
    note.body_text = String::new(); // no plaintext on disk
    note.encrypted = true;
    note.updated = chrono::Utc::now();
    repo.update(&note).map_err(|e| e.to_string())?;
    // Older plaintext snapshots would defeat the encryption, so drop them.
    conn.execute(
        "DELETE FROM note_versions WHERE note_id = ?1",
        rusqlite::params![uuid.as_bytes().to_vec()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Decrypt a note's body back to plaintext (requires an unlocked session).
#[tauri::command]
pub fn decrypt_note_cmd(state: State<'_, AppState>, note_id: String) -> Result<String, String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_crypto::{decrypt_note, payload_from_bytes};
    use jotly_store::NoteRepo;

    let key = state
        .session_key_bytes()
        .ok_or_else(|| "library locked".to_string())?;
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let repo = NoteRepo::new(&conn);
    let mut note = repo
        .get(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    if !note.encrypted {
        return Ok(note.body_text);
    }
    let payload = payload_from_bytes(&note.body_ydoc).map_err(|e| e.to_string())?;
    let plaintext = decrypt_note(&key, &payload).map_err(|e| e.to_string())?;
    // Older builds encrypted plain text; newer ones encrypt sanitized HTML.
    let html = if looks_like_html(&plaintext) {
        jotly_core::sanitize::sanitize(&plaintext)
    } else {
        text_to_html(&plaintext)
    };
    let plaintext = html_to_text(&html);
    note.body_text = plaintext.clone();
    note.body_ydoc = html.into_bytes();
    note.encrypted = false;
    note.updated = chrono::Utc::now();
    repo.update(&note).map_err(|e| e.to_string())?;
    Ok(plaintext)
}

// ── Sharing ───────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct ShareDto {
    pub id: String,
    pub token: String,
    pub target_type: String,
    pub target_id: String,
    pub expires_at: Option<String>,
    pub password_protected: bool,
    pub revoked: bool,
    pub created: String,
}

fn to_share_dto(s: jotly_core::Share) -> ShareDto {
    ShareDto {
        id: s.id.to_string(),
        token: s.token,
        target_type: match s.target_type {
            jotly_core::ShareTarget::Note => "note",
            jotly_core::ShareTarget::Notebook => "notebook",
        }
        .to_string(),
        target_id: s.target_id.to_string(),
        expires_at: s.expires_at.map(|d| d.to_rfc3339()),
        password_protected: s.password_hash.is_some(),
        revoked: s.revoked,
        created: s.created.to_rfc3339(),
    }
}

#[tauri::command]
pub fn create_share_cmd(
    state: State<'_, AppState>,
    target_type: String,
    target_id: String,
    password: Option<String>,
    expires_in_secs: Option<i64>,
) -> Result<ShareDto, String> {
    use jotly_core::{Share, ShareTarget};
    use jotly_store::ShareRepo;

    let target = if target_type == "notebook" {
        ShareTarget::Notebook
    } else {
        ShareTarget::Note
    };
    let password_hash = match password {
        Some(p) if !p.is_empty() => {
            Some(jotly_crypto::hash_password(&p).map_err(|e| e.to_string())?)
        }
        _ => None,
    };
    let expires_at = expires_in_secs.map(|s| chrono::Utc::now() + chrono::Duration::seconds(s));
    let share = Share {
        id: EntityId::now_v7(),
        target_type: target,
        target_id: parse_id(&target_id)?,
        token: EntityId::now_v7().to_string().replace('-', ""),
        password_hash,
        expires_at,
        revoked: false,
        created: chrono::Utc::now(),
    };
    let conn = open_db(&state)?;
    ShareRepo::new(&conn)
        .insert(&share)
        .map_err(|e| e.to_string())?;
    Ok(to_share_dto(share))
}

#[tauri::command]
pub fn list_shares_cmd(
    state: State<'_, AppState>,
    target_id: String,
) -> Result<Vec<ShareDto>, String> {
    use jotly_store::ShareRepo;
    let conn = open_db(&state)?;
    let list = ShareRepo::new(&conn)
        .list_for_target(parse_id(&target_id)?)
        .map_err(|e| e.to_string())?;
    Ok(list.into_iter().map(to_share_dto).collect())
}

#[tauri::command]
pub fn revoke_share_cmd(state: State<'_, AppState>, share_id: String) -> Result<(), String> {
    use jotly_store::ShareRepo;
    let conn = open_db(&state)?;
    ShareRepo::new(&conn)
        .revoke(parse_id(&share_id)?)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[derive(Debug, serde::Serialize)]
pub struct GrantDto {
    pub id: String,
    pub target_type: String,
    pub target_id: String,
    pub role: String,
    pub created: String,
}

#[tauri::command]
pub fn grant_access_cmd(
    state: State<'_, AppState>,
    target_type: String,
    target_id: String,
    grantee_id: Option<String>,
    grantee_email: Option<String>,
    role: String,
) -> Result<GrantDto, String> {
    use jotly_core::{ShareGrant, ShareRole, ShareTarget};
    use jotly_store::ShareRepo;

    let target = if target_type == "notebook" {
        ShareTarget::Notebook
    } else {
        ShareTarget::Note
    };
    let grant = ShareGrant {
        id: EntityId::now_v7(),
        target_type: target,
        target_id: parse_id(&target_id)?,
        grantee_id: grantee_id.as_deref().and_then(|s| parse_id(s).ok()),
        grantee_email,
        role: ShareRole::parse(&role),
        created: chrono::Utc::now(),
        revoked: false,
    };
    let conn = open_db(&state)?;
    ShareRepo::new(&conn)
        .grant(&grant)
        .map_err(|e| e.to_string())?;
    Ok(GrantDto {
        id: grant.id.to_string(),
        target_type,
        target_id: grant.target_id.to_string(),
        role: grant.role.as_str().to_string(),
        created: grant.created.to_rfc3339(),
    })
}

#[tauri::command]
pub fn shared_with_me_cmd(
    state: State<'_, AppState>,
    grantee_id: String,
) -> Result<Vec<GrantDto>, String> {
    use jotly_store::ShareRepo;
    let conn = open_db(&state)?;
    let grants = ShareRepo::new(&conn)
        .grants_for(parse_id(&grantee_id)?)
        .map_err(|e| e.to_string())?;
    Ok(grants
        .into_iter()
        .map(|g| GrantDto {
            id: g.id.to_string(),
            target_type: match g.target_type {
                jotly_core::ShareTarget::Note => "note",
                jotly_core::ShareTarget::Notebook => "notebook",
            }
            .to_string(),
            target_id: g.target_id.to_string(),
            role: g.role.as_str().to_string(),
            created: g.created.to_rfc3339(),
        })
        .collect())
}

// ── Comments ──────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct CommentDto {
    pub id: String,
    pub note_id: String,
    pub parent_id: Option<String>,
    pub author: String,
    pub body: String,
    pub range_start: Option<u32>,
    pub range_end: Option<u32>,
    pub resolved: bool,
    pub created: String,
}

fn to_comment_dto(c: jotly_core::Comment) -> CommentDto {
    CommentDto {
        id: c.id.to_string(),
        note_id: c.note_id.to_string(),
        parent_id: c.parent_id.map(|i| i.to_string()),
        author: c.author,
        body: c.body,
        range_start: c.range_start,
        range_end: c.range_end,
        resolved: c.resolved,
        created: c.created.to_rfc3339(),
    }
}

#[tauri::command]
pub fn add_comment_cmd(
    state: State<'_, AppState>,
    note_id: String,
    author: String,
    body: String,
    parent_id: Option<String>,
    range_start: Option<u32>,
    range_end: Option<u32>,
) -> Result<CommentDto, String> {
    use jotly_core::Comment;
    use jotly_store::CommentRepo;
    let now = chrono::Utc::now();
    let c = Comment {
        id: EntityId::now_v7(),
        note_id: parse_id(&note_id)?,
        parent_id: parent_id.as_deref().and_then(|s| parse_id(s).ok()),
        author,
        body,
        range_start,
        range_end,
        resolved: false,
        created: now,
        updated: now,
    };
    let conn = open_db(&state)?;
    CommentRepo::new(&conn)
        .insert(&c)
        .map_err(|e| e.to_string())?;
    Ok(to_comment_dto(c))
}

#[tauri::command]
pub fn list_comments_cmd(
    state: State<'_, AppState>,
    note_id: String,
) -> Result<Vec<CommentDto>, String> {
    use jotly_store::CommentRepo;
    let conn = open_db(&state)?;
    let list = CommentRepo::new(&conn)
        .list_for_note(parse_id(&note_id)?)
        .map_err(|e| e.to_string())?;
    Ok(list.into_iter().map(to_comment_dto).collect())
}

#[tauri::command]
pub fn resolve_comment_cmd(
    state: State<'_, AppState>,
    comment_id: String,
    resolved: bool,
) -> Result<(), String> {
    use jotly_store::CommentRepo;
    let conn = open_db(&state)?;
    CommentRepo::new(&conn)
        .resolve(parse_id(&comment_id)?, resolved)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// ── Presence ──────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct PresenceDto {
    pub note_id: String,
    pub client_id: u64,
    pub user_name: String,
    pub color: String,
    pub cursor: u32,
}

#[tauri::command]
pub fn set_presence_cmd(
    state: State<'_, AppState>,
    note_id: String,
    client_id: u64,
    user_name: String,
    color: String,
    cursor: u32,
) -> Result<(), String> {
    let note = parse_id(&note_id)?;
    state
        .inner
        .lock()
        .unwrap()
        .presence
        .update(jotly_core::Presence {
            note_id: note,
            client_id,
            user_name,
            color,
            cursor,
            last_seen_ms: 0,
        });
    Ok(())
}

#[tauri::command]
pub fn get_presence_cmd(
    state: State<'_, AppState>,
    note_id: String,
) -> Result<Vec<PresenceDto>, String> {
    let note = parse_id(&note_id)?;
    let snapshot = state
        .inner
        .lock()
        .unwrap()
        .presence
        .snapshot(note, std::time::Duration::from_secs(30));
    Ok(snapshot
        .into_iter()
        .map(|p| PresenceDto {
            note_id: p.note_id.to_string(),
            client_id: p.client_id,
            user_name: p.user_name,
            color: p.color,
            cursor: p.cursor,
        })
        .collect())
}

// ── Web clipper ───────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
pub struct ClipperInfoDto {
    pub running: bool,
    pub port: Option<u16>,
    /// First 8 chars of the per-install token, shown once for pairing.
    pub pairing_code: Option<String>,
}

#[tauri::command]
pub fn clipper_info(state: State<'_, AppState>) -> ClipperInfoDto {
    match state.clipper_info() {
        Some((port, token)) => ClipperInfoDto {
            running: true,
            port: Some(port),
            pairing_code: Some(crate::clipper::pairing_code(&token)),
        },
        None => ClipperInfoDto {
            running: false,
            port: None,
            pairing_code: None,
        },
    }
}

// ── AI assistant (optional, off by default) ───────────────────────────────

#[tauri::command]
pub fn ai_get_settings(state: State<'_, AppState>) -> jotly_ai::AiSettings {
    state.ai_settings()
}

#[tauri::command]
pub fn ai_set_settings(
    state: State<'_, AppState>,
    settings: jotly_ai::AiSettings,
) -> Result<(), String> {
    state.set_ai_settings(settings)
}

#[derive(Debug, serde::Serialize)]
pub struct AiPromptDto {
    pub system: String,
    pub user: String,
    pub feature: String,
    pub base_url: String,
    pub model: String,
}

/// Build a prompt for a feature. Runs the guardrails (disabled, per-feature
/// opt-in, encrypted notes, context budget) before anything leaves the device.
#[tauri::command]
pub fn ai_build_prompt(
    state: State<'_, AppState>,
    feature: String,
    note_id: String,
) -> Result<AiPromptDto, String> {
    use jotly_ai::{build_prompt, AiFeature, NoteContext};
    use jotly_store::NoteRepo;

    let feat = match feature.as_str() {
        "summarize" => AiFeature::Summarize,
        "action_items" => AiFeature::ExtractActionItems,
        "suggest_tags" => AiFeature::SuggestTags,
        "ask_notes" => AiFeature::AskNotes,
        _ => return Err(format!("unknown AI feature: {feature}")),
    };
    let settings = state.ai_settings();
    let conn = open_db(&state)?;
    let note = NoteRepo::new(&conn)
        .get(parse_id(&note_id)?)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "note not found".to_string())?;
    let ctx = NoteContext::from(&note);
    let built = build_prompt(&settings, feat, &ctx).map_err(|e| e.to_string())?;
    Ok(AiPromptDto {
        system: built.system,
        user: built.user,
        feature: built.feature,
        base_url: settings.base_url,
        model: settings.model,
    })
}

/// Parse a tag suggestion and attach the tags to the note.
#[tauri::command]
pub fn ai_apply_tags(
    state: State<'_, AppState>,
    note_id: String,
    response: String,
) -> Result<Vec<String>, String> {
    let _sync = crate::folder_sync::KickOnDrop;
    use jotly_store::{NoteTagRepo, TagRepo};

    let tags = jotly_ai::parse_tags(&response);
    if tags.is_empty() {
        return Ok(tags);
    }
    let uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let tag_repo = TagRepo::new(&conn);
    let mut ids = Vec::new();
    for name in &tags {
        let existing = tag_repo.list().map_err(|e| e.to_string())?;
        let id = match existing.iter().find(|t| t.name.eq_ignore_ascii_case(name)) {
            Some(t) => t.id,
            None => {
                let id = EntityId::now_v7();
                let now = chrono::Utc::now();
                tag_repo
                    .insert(&jotly_core::Tag {
                        id,
                        name: name.clone(),
                        parent_id: None,
                        color: None,
                        created: now,
                        updated: now,
                        deleted_at: None,
                    })
                    .map_err(|e| e.to_string())?;
                id
            }
        };
        ids.push(id);
    }
    NoteTagRepo::new(&conn)
        .set_for_note(uuid, &ids)
        .map_err(|e| e.to_string())?;
    Ok(tags)
}

/// Parse action items and create tasks for the note.
#[tauri::command]
pub fn ai_apply_action_items(
    state: State<'_, AppState>,
    note_id: String,
    response: String,
) -> Result<Vec<String>, String> {
    use jotly_store::TaskRepo;

    let items = jotly_ai::parse_action_items(&response);
    let note_uuid = parse_id(&note_id)?;
    let conn = open_db(&state)?;
    let repo = TaskRepo::new(&conn);
    let now = chrono::Utc::now();
    for (i, title) in items.iter().enumerate() {
        let _ = i;
        repo.insert(&jotly_core::Task {
            id: EntityId::now_v7(),
            note_id: Some(note_uuid),
            title: title.clone(),
            done: false,
            due_at: None,
            remind_at: None,
            repeat_rule: None,
            priority: jotly_core::TaskPriority::Normal,
            assignee: None,
            created: now,
            updated: now,
            deleted_at: None,
        })
        .map_err(|e| e.to_string())?;
    }
    Ok(items)
}

// ── Cloud folder backup ─────────────────────────────────────────────────────

fn data_dir(state: &State<'_, AppState>) -> Result<std::path::PathBuf, String> {
    let db = state.db_path().map_err(|e| e.to_string())?;
    db.parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "no data dir".to_string())
}

#[tauri::command]
pub fn get_cloud_backup(
    state: State<'_, AppState>,
) -> Result<crate::cloud_backup::CloudBackupConfig, String> {
    Ok(crate::cloud_backup::load_config(&data_dir(&state)?))
}

/// Set (or clear, with an empty folder) the cloud backup folder and interval.
#[tauri::command]
pub async fn set_cloud_backup(
    state: State<'_, AppState>,
    folder: Option<String>,
    interval_minutes: u64,
    include_markdown: bool,
) -> Result<crate::cloud_backup::CloudBackupConfig, String> {
    let dir = data_dir(&state)?;
    let mut cfg = crate::cloud_backup::load_config(&dir);
    let folder = folder
        .map(|f| f.trim().trim_matches('"').to_string())
        .filter(|f| !f.is_empty());
    if let Some(f) = &folder {
        if !std::path::Path::new(f).is_dir() {
            return Err(format!("Folder not found: {f}"));
        }
    }
    cfg.folder = folder;
    cfg.interval_minutes = interval_minutes;
    cfg.include_markdown = include_markdown;
    cfg.last_error = None;
    crate::cloud_backup::save_config(&dir, &cfg)?;
    Ok(cfg)
}

#[tauri::command]
pub async fn run_cloud_backup(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<crate::cloud_backup::CloudBackupResult, String> {
    let dir = data_dir(&state)?;
    crate::folder_sync::off_main(move || crate::cloud_backup::run(&dir, force.unwrap_or(false)))
        .await
}

/// Whether another computer saved newer notes to the backup folder.
#[tauri::command]
pub async fn cloud_backup_status(
    state: State<'_, AppState>,
) -> Result<crate::cloud_backup::CloudStatus, String> {
    let dir = data_dir(&state)?;
    crate::folder_sync::off_main(move || Ok(crate::cloud_backup::status(&dir))).await
}

#[tauri::command]
pub async fn detect_cloud_folders() -> Result<Vec<crate::cloud_backup::CloudFolder>, String> {
    // Off the main thread: on macOS, looking in ~/Library/CloudStorage can wait
    // on File Provider or a privacy prompt, which froze the window.
    crate::folder_sync::off_main(|| Ok(crate::cloud_backup::detect_folders())).await
}

#[tauri::command]
pub async fn list_cloud_snapshots(
    state: State<'_, AppState>,
) -> Result<Vec<crate::cloud_backup::CloudSnapshot>, String> {
    let dir = data_dir(&state)?;
    crate::folder_sync::off_main(move || Ok(crate::cloud_backup::list_snapshots(&dir))).await
}

/// Replace the local library with a snapshot from the backup folder.
#[tauri::command]
pub async fn restore_cloud_snapshot(
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    let dir = data_dir(&state)?;
    crate::folder_sync::off_main(move || {
        crate::folder_sync::replacing_library(|| {
            crate::cloud_backup::restore(&dir, std::path::Path::new(&path))
        })
    })
    .await
}

// ── About ───────────────────────────────────────────────────────────────────

#[derive(serde::Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub tauri: String,
    pub webview: String,
    pub os: String,
    pub arch: String,
}

#[cfg(windows)]
fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    cmd
}

fn os_description() -> String {
    let out = |prog: &str, args: &[&str]| {
        hidden(std::process::Command::new(prog).args(args))
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    match std::env::consts::OS {
        // "Microsoft Windows [Version 10.0.26100.1234]" -> "Windows 10.0.26100.1234"
        "windows" => out("cmd", &["/C", "ver"])
            .and_then(|v| {
                v.split("Version ")
                    .nth(1)
                    .map(|x| format!("Windows {}", x.trim_end_matches(']')))
            })
            .unwrap_or_else(|| "Windows".into()),
        "macos" => out("sw_vers", &["-productVersion"])
            .map(|v| format!("macOS {v}"))
            .unwrap_or_else(|| "macOS".into()),
        _ => std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|s| {
                s.lines().find_map(|l| {
                    l.strip_prefix("PRETTY_NAME=")
                        .map(|v| v.trim_matches('"').to_string())
                })
            })
            .unwrap_or_else(|| "Linux".into()),
    }
}

#[tauri::command]
pub fn app_info(app: tauri::AppHandle) -> AppInfo {
    let pkg = app.package_info();
    AppInfo {
        name: pkg.name.clone(),
        version: pkg.version.to_string(),
        tauri: tauri::VERSION.to_string(),
        webview: tauri::webview_version().unwrap_or_default(),
        os: os_description(),
        arch: std::env::consts::ARCH.to_string(),
    }
}

/// Open one of Jotly's own web pages in the default browser. Only https links
/// to the project are allowed, so the webview can't launch arbitrary programs.
#[tauri::command]
pub fn open_project_url(url: String) -> Result<(), String> {
    const ALLOWED: &[&str] = &[
        "https://github.com/atifrather001/jotly",
        "https://nexasecureai.com",
    ];
    if !ALLOWED
        .iter()
        .any(|p| url == *p || url.starts_with(&format!("{p}/")))
        || url
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '&' || c == '^' || c == '|')
    {
        return Err("This link can't be opened".into());
    }
    spawn_system_open(&url)
}

/// Hand a URL to the operating system (default browser or mail app). No shell
/// is involved: the URL is passed as a single argument.
fn spawn_system_open(url: &str) -> Result<(), String> {
    let mut cmd = match std::env::consts::OS {
        "windows" => {
            let mut c = std::process::Command::new("rundll32");
            c.args(["url.dll,FileProtocolHandler", url]);
            c
        }
        "macos" => {
            let mut c = std::process::Command::new("open");
            c.arg(url);
            c
        }
        _ => {
            let mut c = std::process::Command::new("xdg-open");
            c.arg(url);
            c
        }
    };
    hidden(&mut cmd)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Longest URL handed to the OS. Mail apps on Windows cut mailto links at
/// about 2,000 characters; the UI shortens long note bodies to fit.
const MAX_EXTERNAL_URL: usize = 32_000;

/// Check a link from a note before it leaves Jotly: only web pages (http/https)
/// and mail links (mailto) are allowed, never files or custom app schemes.
pub fn check_external_url(url: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    let scheme_ok = lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:");
    if !scheme_ok {
        return Err("Only web (http/https) and email links can be opened".into());
    }
    if url.len() > MAX_EXTERNAL_URL {
        return Err("This link is too long to open".into());
    }
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '<' || c == '>')
    {
        return Err("This link contains characters that can't be opened".into());
    }
    Ok(())
}

/// Open a link from a note in the default browser, or a mailto link in the
/// default mail app (used by Ctrl/Cmd-click on links and "Email note").
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    check_external_url(&url)?;
    spawn_system_open(&url)
}

/// Third-party license inventory shipped with the app.
#[tauri::command]
pub fn third_party_licenses() -> &'static str {
    include_str!("../../../../THIRD_PARTY_LICENSES.md")
}

#[cfg(test)]
mod external_url_tests {
    use super::check_external_url;

    #[test]
    fn allows_web_and_mail_links() {
        assert!(check_external_url("https://example.com/a?b=1&c=2").is_ok());
        assert!(check_external_url("HTTP://example.com").is_ok());
        assert!(check_external_url("mailto:?subject=Hi&body=Line%201%0D%0ALine%202").is_ok());
    }

    #[test]
    fn rejects_other_schemes_and_odd_characters() {
        assert!(check_external_url("file:///etc/passwd").is_err());
        assert!(check_external_url("javascript:alert(1)").is_err());
        assert!(check_external_url("ms-settings:").is_err());
        assert!(check_external_url("https://example.com/a b").is_err());
        assert!(check_external_url("https://example.com/\"x").is_err());
        assert!(check_external_url("https://example.com/\nx").is_err());
    }
}
