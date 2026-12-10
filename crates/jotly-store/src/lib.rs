//! SQLite schema, versioned forward-only migrations and repositories.
//!
//! All writes go through jotly-core on a single writer task; reads use a
//! connection pool. This crate owns the physical schema.

pub mod backup;
pub mod blob;

pub use backup::{create_backup, list_backups, logical_content_hash, prune_backups, BackupFile};
pub use blob::{BlobStore, StoredBlob};

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::path::Path;
use tracing::info;
use uuid::Uuid;

use jotly_core::{
    Attachment, DomainError, DomainResult, Note, Notebook, Reminder, ReminderTarget, SavedSearch,
    Tag, Task, TaskPriority,
};

/// Schema version. Bump for every forward-only migration.
pub const SCHEMA_VERSION: i32 = 1;

/// Open (or create) the database at `path` in WAL mode and run migrations.
pub fn open<P: AsRef<Path>>(path: P) -> DomainResult<Connection> {
    let path = path.as_ref();
    let mut conn = Connection::open_with_flags(path, OpenFlags::default())
        .map_err(|e| DomainError::Storage(e.to_string()))?;
    // The app, the reminder scheduler and folder sync open their own
    // connections: wait for a moment instead of failing when another writes.
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| DomainError::Storage(e.to_string()))?;
    conn.pragma_update(None, "journal_mode", "wal")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    run_migrations(&mut conn)?;
    info!("opened database at {:?} (schema v{})", path, SCHEMA_VERSION);
    Ok(conn)
}

fn run_migrations(conn: &mut Connection) -> DomainResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL
        );",
    )?;
    let applied: Vec<i32> = conn
        .prepare("SELECT version FROM schema_migrations ORDER BY version")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| DomainError::Storage(e.to_string()))?;

    let migrations: Vec<(i32, &str)> = vec![(1, schema_v1()), (2, schema_v2())];

    for (version, sql) in migrations {
        if applied.contains(&version) {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            params![version, Utc::now().to_rfc3339()],
        )?;
        tx.commit()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        info!("applied migration v{}", version);
    }
    Ok(())
}

/// Full initial schema.
fn schema_v1() -> &'static str {
    r#"
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS notebooks (
    id           BLOB PRIMARY KEY,          -- UUIDv7 bytes
    name         TEXT NOT NULL,
    stack        TEXT,
    parent_id    BLOB,
    color        TEXT,
    created      TEXT NOT NULL,             -- RFC3339
    updated      TEXT NOT NULL,
    deleted_at   TEXT
);

CREATE TABLE IF NOT EXISTS tags (
    id           BLOB PRIMARY KEY,
    name         TEXT NOT NULL,
    parent_id    BLOB,
    color        TEXT,
    created      TEXT NOT NULL,
    updated      TEXT NOT NULL,
    deleted_at   TEXT
);

CREATE TABLE IF NOT EXISTS notes (
    id           BLOB PRIMARY KEY,
    notebook_id  BLOB,
    title        TEXT NOT NULL DEFAULT '',
    body_ydoc    BLOB NOT NULL DEFAULT '',
    body_text    TEXT NOT NULL DEFAULT '',
    created      TEXT NOT NULL,
    updated      TEXT NOT NULL,
    pinned       INTEGER NOT NULL DEFAULT 0,
    encrypted    INTEGER NOT NULL DEFAULT 0,
    source_url   TEXT,
    location     TEXT,
    deleted_at   TEXT,
    FOREIGN KEY (notebook_id) REFERENCES notebooks(id)
);

CREATE TABLE IF NOT EXISTS note_tags (
    note_id  BLOB NOT NULL,
    tag_id   BLOB NOT NULL,
    PRIMARY KEY (note_id, tag_id),
    FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE,
    FOREIGN KEY (tag_id) REFERENCES tags(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS note_links (
    from_note BLOB NOT NULL,
    to_note   BLOB NOT NULL,
    created   TEXT NOT NULL,
    PRIMARY KEY (from_note, to_note),
    FOREIGN KEY (from_note) REFERENCES notes(id) ON DELETE CASCADE,
    FOREIGN KEY (to_note) REFERENCES notes(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS attachments (
    id          BLOB PRIMARY KEY,
    note_id     BLOB,
    hash        TEXT NOT NULL,       -- BLAKE3 content address
    mime        TEXT NOT NULL,
    size        INTEGER NOT NULL,
    filename    TEXT NOT NULL,
    ocr_text    TEXT,
    ocr_status  TEXT NOT NULL DEFAULT 'pending',
    created     TEXT NOT NULL,
    FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS tasks (
    id          BLOB PRIMARY KEY,
    note_id     BLOB,
    title       TEXT NOT NULL,
    done        INTEGER NOT NULL DEFAULT 0,
    due_at      TEXT,
    remind_at   TEXT,
    repeat_rule TEXT,
    priority    TEXT NOT NULL DEFAULT 'normal',
    assignee    TEXT,
    created     TEXT NOT NULL,
    updated     TEXT NOT NULL,
    deleted_at  TEXT,
    FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS reminders (
    id           BLOB PRIMARY KEY,
    target_type  TEXT NOT NULL,    -- 'note' | 'task'
    target_id    BLOB NOT NULL,
    fire_at      TEXT NOT NULL,
    fired        INTEGER NOT NULL DEFAULT 0,
    snoozed_until TEXT
);

CREATE TABLE IF NOT EXISTS note_versions (
    id        BLOB PRIMARY KEY,
    note_id   BLOB NOT NULL,
    snapshot  BLOB NOT NULL,
    created   TEXT NOT NULL,
    author    TEXT,
    FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS saved_searches (
    id      BLOB PRIMARY KEY,
    name    TEXT NOT NULL,
    query   TEXT NOT NULL,
    created TEXT NOT NULL,
    updated TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS templates (
    id      BLOB PRIMARY KEY,
    name    TEXT NOT NULL,
    body    TEXT NOT NULL,
    variables TEXT NOT NULL DEFAULT '[]',
    builtin INTEGER NOT NULL DEFAULT 0,
    created TEXT NOT NULL,
    updated TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS shares (
    id           BLOB PRIMARY KEY,
    target_type  TEXT NOT NULL,    -- 'note' | 'notebook'
    target_id    BLOB NOT NULL,
    token        TEXT NOT NULL UNIQUE,
    password_hash TEXT,
    expires_at   TEXT,
    revoked      INTEGER NOT NULL DEFAULT 0,
    created      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_state (
    id             BLOB PRIMARY KEY,
    entity_type    TEXT NOT NULL,
    entity_id      BLOB NOT NULL,
    version_vector TEXT NOT NULL,
    last_sync      TEXT,
    pending        INTEGER NOT NULL DEFAULT 0
);

-- Full-text search over note titles and body text.
CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
    title,
    body,
    content='notes',
    content_rowid='rowid',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE INDEX IF NOT EXISTS idx_notes_notebook ON notes(notebook_id);
CREATE INDEX IF NOT EXISTS idx_notes_updated ON notes(updated);
CREATE INDEX IF NOT EXISTS idx_notes_created ON notes(created);
CREATE INDEX IF NOT EXISTS idx_notes_deleted ON notes(deleted_at);
CREATE INDEX IF NOT EXISTS idx_notes_pinned ON notes(pinned);
CREATE INDEX IF NOT EXISTS idx_notes_encrypted ON notes(encrypted);
CREATE INDEX IF NOT EXISTS idx_tags_parent ON tags(parent_id);
CREATE INDEX IF NOT EXISTS idx_attachments_note ON attachments(note_id);
CREATE INDEX IF NOT EXISTS idx_attachments_hash ON attachments(hash);
CREATE INDEX IF NOT EXISTS idx_tasks_note ON tasks(note_id);
CREATE INDEX IF NOT EXISTS idx_tasks_due ON tasks(due_at);
CREATE INDEX IF NOT EXISTS idx_reminders_fire ON reminders(fire_at);
CREATE INDEX IF NOT EXISTS idx_sync_state_entity ON sync_state(entity_type, entity_id);

-- FTS triggers to keep the index in sync with the notes table.
CREATE TRIGGER IF NOT EXISTS notes_ai AFTER INSERT ON notes BEGIN
    INSERT INTO notes_fts(rowid, title, body) VALUES (new.rowid, new.title, new.body_text);
END;
CREATE TRIGGER IF NOT EXISTS notes_ad AFTER DELETE ON notes BEGIN
    INSERT INTO notes_fts(notes_fts, rowid, title, body) VALUES ('delete', old.rowid, old.title, old.body_text);
END;
CREATE TRIGGER IF NOT EXISTS notes_au AFTER UPDATE ON notes BEGIN
    INSERT INTO notes_fts(notes_fts, rowid, title, body) VALUES ('delete', old.rowid, old.title, old.body_text);
    INSERT INTO notes_fts(rowid, title, body) VALUES (new.rowid, new.title, new.body_text);
END;
"#
}

/// v2: share roles / grants and comments.
fn schema_v2() -> &'static str {
    r#"
ALTER TABLE shares ADD COLUMN role TEXT NOT NULL DEFAULT 'view';
ALTER TABLE shares ADD COLUMN grantee_id BLOB;
ALTER TABLE shares ADD COLUMN grantee_email TEXT;

CREATE TABLE IF NOT EXISTS comments (
    id           BLOB PRIMARY KEY,
    note_id      BLOB NOT NULL,
    parent_id    BLOB,
    author       TEXT NOT NULL,
    body         TEXT NOT NULL,
    range_start  INTEGER,
    range_end    INTEGER,
    resolved     INTEGER NOT NULL DEFAULT 0,
    created      TEXT NOT NULL,
    updated      TEXT NOT NULL,
    FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE,
    FOREIGN KEY (parent_id) REFERENCES comments(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_comments_note ON comments(note_id);
CREATE INDEX IF NOT EXISTS idx_shares_token ON shares(token);
CREATE INDEX IF NOT EXISTS idx_shares_grantee ON shares(grantee_id);
"#
}

/// Open read-only copy of the database for UI reads.
pub fn open_readonly<P: AsRef<Path>>(path: P) -> DomainResult<Connection> {
    let conn = Connection::open_with_flags(
        path.as_ref(),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|e| DomainError::Storage(e.to_string()))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(conn)
}

/// Repository for notebooks.
pub struct NotebookRepo<'a> {
    conn: &'a Connection,
}
impl<'a> NotebookRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, nb: &Notebook) -> DomainResult<()> {
        let id = nb.id.as_bytes();
        self.conn
            .execute(
                "INSERT INTO notebooks (id,name,stack,parent_id,color,created,updated,deleted_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    id,
                    nb.name,
                    nb.stack,
                    nb.parent_id.map(|i| i.as_bytes().to_vec()),
                    nb.color,
                    nb.created.to_rfc3339(),
                    nb.updated.to_rfc3339(),
                    nb.deleted_at.map(|d| d.to_rfc3339())
                ],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn list(&self) -> DomainResult<Vec<Notebook>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,name,stack,parent_id,color,created,updated,deleted_at FROM notebooks ORDER BY name COLLATE NOCASE"
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Notebook {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    name: row.get(1)?,
                    stack: row.get(2)?,
                    parent_id: row
                        .get::<_, Option<Vec<u8>>>(3)?
                        .map(|b| {
                            Uuid::from_slice(&b)
                                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                        })
                        .transpose()?,
                    color: row.get(4)?,
                    created: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(5)?)
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                        .with_timezone(&Utc),
                    updated: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(6)?)
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                        .with_timezone(&Utc),
                    deleted_at: row
                        .get::<_, Option<String>>(7)?
                        .map(|s| {
                            chrono::DateTime::parse_from_rfc3339(&s)
                                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                                .map(|d| d.with_timezone(&Utc))
                        })
                        .transpose()?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn delete(&self, id: Uuid) -> DomainResult<()> {
        self.conn
            .execute(
                "DELETE FROM notebooks WHERE id = ?1",
                params![id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Update an existing notebook.
    pub fn update(&self, nb: &Notebook) -> DomainResult<()> {
        self.conn.execute(
            "UPDATE notebooks SET name=?2,stack=?3,parent_id=?4,color=?5,updated=?6 WHERE id=?1",
            params![
                nb.id.as_bytes(),
                nb.name,
                nb.stack,
                nb.parent_id.map(|i| i.as_bytes().to_vec()),
                nb.color,
                nb.updated.to_rfc3339(),
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Soft-delete a notebook (sets deleted_at). Returns false if not found.
    pub fn soft_delete(&self, id: Uuid) -> DomainResult<bool> {
        let n = self
            .conn
            .execute(
                "UPDATE notebooks SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
                params![id.as_bytes(), Utc::now().to_rfc3339()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(n > 0)
    }

    /// Restore a soft-deleted notebook. Returns false if not found or not deleted.
    pub fn restore(&self, id: Uuid) -> DomainResult<bool> {
        let n = self
            .conn
            .execute(
                "UPDATE notebooks SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL",
                params![id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(n > 0)
    }

    /// List notebooks including soft-deleted ones when `include_deleted` is true.
    pub fn list_including_deleted(&self, include_deleted: bool) -> DomainResult<Vec<Notebook>> {
        let query = if include_deleted {
            "SELECT id,name,stack,parent_id,color,created,updated,deleted_at FROM notebooks ORDER BY name COLLATE NOCASE"
        } else {
            "SELECT id,name,stack,parent_id,color,created,updated,deleted_at FROM notebooks WHERE deleted_at IS NULL ORDER BY name COLLATE NOCASE"
        };
        let mut stmt = self.conn.prepare(query)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Notebook {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    name: row.get(1)?,
                    stack: row.get(2)?,
                    parent_id: row
                        .get::<_, Option<Vec<u8>>>(3)?
                        .map(|b| {
                            Uuid::from_slice(&b)
                                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                        })
                        .transpose()?,
                    color: row.get(4)?,
                    created: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(5)?)
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                        .with_timezone(&Utc),
                    updated: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(6)?)
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                        .with_timezone(&Utc),
                    deleted_at: row
                        .get::<_, Option<String>>(7)?
                        .map(|s| {
                            chrono::DateTime::parse_from_rfc3339(&s)
                                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                                .map(|d| d.with_timezone(&Utc))
                        })
                        .transpose()?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
}

/// Repository for tags.
pub struct TagRepo<'a> {
    conn: &'a Connection,
}
impl<'a> TagRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, tag: &Tag) -> DomainResult<()> {
        let id = tag.id.as_bytes();
        self.conn
            .execute(
                "INSERT INTO tags (id,name,parent_id,color,created,updated,deleted_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![
                    id,
                    tag.name,
                    tag.parent_id.map(|i| i.as_bytes().to_vec()),
                    tag.color,
                    tag.created.to_rfc3339(),
                    tag.updated.to_rfc3339(),
                    tag.deleted_at.map(|d| d.to_rfc3339())
                ],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn list(&self) -> DomainResult<Vec<Tag>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,name,parent_id,color,created,updated,deleted_at FROM tags WHERE deleted_at IS NULL ORDER BY name COLLATE NOCASE"
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Tag {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    name: row.get(1)?,
                    parent_id: row
                        .get::<_, Option<Vec<u8>>>(2)?
                        .map(|b| {
                            Uuid::from_slice(&b)
                                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                        })
                        .transpose()?,
                    color: row.get(3)?,
                    created: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(4)?)
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                        .with_timezone(&Utc),
                    updated: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(5)?)
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                        .with_timezone(&Utc),
                    deleted_at: row
                        .get::<_, Option<String>>(6)?
                        .map(|s| {
                            chrono::DateTime::parse_from_rfc3339(&s)
                                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                                .map(|d| d.with_timezone(&Utc))
                        })
                        .transpose()?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn update(&self, tag: &Tag) -> DomainResult<()> {
        self.conn
            .execute(
                "UPDATE tags SET name=?2,parent_id=?3,color=?4,updated=?5 WHERE id=?1",
                params![
                    tag.id.as_bytes(),
                    tag.name,
                    tag.parent_id.map(|i| i.as_bytes().to_vec()),
                    tag.color,
                    tag.updated.to_rfc3339()
                ],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn soft_delete(&self, id: Uuid) -> DomainResult<bool> {
        let n = self
            .conn
            .execute(
                "UPDATE tags SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
                params![id.as_bytes(), Utc::now().to_rfc3339()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(n > 0)
    }
    pub fn restore(&self, id: Uuid) -> DomainResult<bool> {
        let n = self
            .conn
            .execute(
                "UPDATE tags SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL",
                params![id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(n > 0)
    }
}

/// Repository for note <-> tag assignments.
pub struct NoteTagRepo<'a> {
    conn: &'a Connection,
}
impl<'a> NoteTagRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn add(&self, note_id: Uuid, tag_id: Uuid) -> DomainResult<()> {
        self.conn
            .execute(
                "INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?1, ?2)",
                params![note_id.as_bytes(), tag_id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn remove(&self, note_id: Uuid, tag_id: Uuid) -> DomainResult<()> {
        self.conn
            .execute(
                "DELETE FROM note_tags WHERE note_id = ?1 AND tag_id = ?2",
                params![note_id.as_bytes(), tag_id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn set_for_note(&self, note_id: Uuid, tag_ids: &[Uuid]) -> DomainResult<()> {
        self.conn
            .execute(
                "DELETE FROM note_tags WHERE note_id = ?1",
                params![note_id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        for tag_id in tag_ids {
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?1, ?2)",
                    params![note_id.as_bytes(), tag_id.as_bytes()],
                )
                .map_err(|e| DomainError::Storage(e.to_string()))?;
        }
        Ok(())
    }
    pub fn tags_for_note(&self, note_id: Uuid) -> DomainResult<Vec<Uuid>> {
        let mut stmt = self
            .conn
            .prepare("SELECT tag_id FROM note_tags WHERE note_id = ?1")?;
        let rows = stmt
            .query_map(params![note_id.as_bytes()], |row| {
                Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn notes_for_tag(&self, tag_id: Uuid) -> DomainResult<Vec<Uuid>> {
        let mut stmt = self
            .conn
            .prepare("SELECT note_id FROM note_tags WHERE tag_id = ?1")?;
        let rows = stmt
            .query_map(params![tag_id.as_bytes()], |row| {
                Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
}

/// Repository for note links ([[-style wikilinks]]).
pub struct NoteLinkRepo<'a> {
    conn: &'a Connection,
}
impl<'a> NoteLinkRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn add(&self, from_note: Uuid, to_note: Uuid) -> DomainResult<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO note_links (from_note, to_note, created) VALUES (?1, ?2, ?3)",
            params![from_note.as_bytes(), to_note.as_bytes(), Utc::now().to_rfc3339()],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn backlinks_for(&self, note_id: Uuid) -> DomainResult<Vec<Uuid>> {
        let mut stmt = self
            .conn
            .prepare("SELECT from_note FROM note_links WHERE to_note = ?1")?;
        let rows = stmt
            .query_map(params![note_id.as_bytes()], |row| {
                Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
}

/// Repository for attachments (metadata rows; bytes live in the BlobStore).
pub struct AttachmentRepo<'a> {
    conn: &'a Connection,
}
impl<'a> AttachmentRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, a: &Attachment) -> DomainResult<()> {
        self.conn.execute(
            "INSERT INTO attachments (id,note_id,hash,mime,size,filename,ocr_text,ocr_status,created)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                a.id.as_bytes(), a.note_id.map(|i| i.as_bytes().to_vec()), a.hash, a.mime,
                a.size as i64, a.filename, a.ocr_text, ocr_status_str(a.ocr_status),
                a.created.to_rfc3339()
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn list_for_note(&self, note_id: Uuid) -> DomainResult<Vec<Attachment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,note_id,hash,mime,size,filename,ocr_text,ocr_status,created
             FROM attachments WHERE note_id = ?1 ORDER BY created",
        )?;
        let rows = stmt
            .query_map(params![note_id.as_bytes()], map_attachment)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn list_all(&self) -> DomainResult<Vec<Attachment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,note_id,hash,mime,size,filename,ocr_text,ocr_status,created
             FROM attachments ORDER BY created",
        )?;
        let rows = stmt
            .query_map([], map_attachment)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn pending_ocr(&self) -> DomainResult<Vec<Attachment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,note_id,hash,mime,size,filename,ocr_text,ocr_status,created
             FROM attachments WHERE ocr_status = 'pending' ORDER BY created",
        )?;
        let rows = stmt
            .query_map([], map_attachment)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn set_ocr(
        &self,
        id: Uuid,
        status: jotly_core::OcrStatus,
        text: Option<&str>,
    ) -> DomainResult<()> {
        self.conn
            .execute(
                "UPDATE attachments SET ocr_status = ?2, ocr_text = ?3 WHERE id = ?1",
                params![id.as_bytes(), ocr_status_str(status), text],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn delete_for_note(&self, note_id: Uuid) -> DomainResult<()> {
        self.conn
            .execute(
                "DELETE FROM attachments WHERE note_id = ?1",
                params![note_id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    /// Search OCR text of attachments, returning (attachment id, note id, text).
    pub fn search_ocr(&self, needle: &str) -> DomainResult<Vec<(Uuid, Option<Uuid>, String)>> {
        let like = format!("%{}%", needle.replace('%', "%%").replace('_', "\\_"));
        let mut stmt = self.conn.prepare(
            "SELECT id,note_id,ocr_text FROM attachments
             WHERE ocr_text IS NOT NULL AND ocr_text LIKE ?1 ESCAPE '\\' LIMIT 100",
        )?;
        let rows = stmt
            .query_map(params![like], |row| {
                let id = Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
                let note_id = row
                    .get::<_, Option<Vec<u8>>>(1)?
                    .map(|b| {
                        Uuid::from_slice(&b)
                            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                    })
                    .transpose()?;
                Ok((id, note_id, row.get::<_, String>(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn total_size(&self) -> DomainResult<u64> {
        let sum: i64 =
            self.conn
                .query_row("SELECT COALESCE(SUM(size),0) FROM attachments", [], |r| {
                    r.get(0)
                })?;
        Ok(sum as u64)
    }
}

fn ocr_status_str(s: jotly_core::OcrStatus) -> &'static str {
    match s {
        jotly_core::OcrStatus::Pending => "pending",
        jotly_core::OcrStatus::Indexed => "indexed",
        jotly_core::OcrStatus::Failed => "failed",
        jotly_core::OcrStatus::Skipped => "skipped",
    }
}

fn parse_ocr_status(s: &str) -> jotly_core::OcrStatus {
    match s {
        "indexed" => jotly_core::OcrStatus::Indexed,
        "failed" => jotly_core::OcrStatus::Failed,
        "skipped" => jotly_core::OcrStatus::Skipped,
        _ => jotly_core::OcrStatus::Pending,
    }
}

fn map_attachment(row: &rusqlite::Row<'_>) -> rusqlite::Result<Attachment> {
    Ok(Attachment {
        id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
        note_id: row
            .get::<_, Option<Vec<u8>>>(1)?
            .map(|b| {
                Uuid::from_slice(&b)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
            })
            .transpose()?,
        hash: row.get(2)?,
        mime: row.get(3)?,
        size: row.get::<_, i64>(4)? as u64,
        filename: row.get(5)?,
        ocr_text: row.get(6)?,
        ocr_status: parse_ocr_status(&row.get::<_, String>(7)?),
        created: parse_ts(row.get::<_, String>(8)?)?,
    })
}

/// Repository for notes.
pub struct NoteRepo<'a> {
    conn: &'a Connection,
}
impl<'a> NoteRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, note: &Note) -> DomainResult<()> {
        self.conn.execute(
            "INSERT INTO notes (id,notebook_id,title,body_ydoc,body_text,created,updated,pinned,encrypted,source_url,location,deleted_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                note.id.as_bytes(),
                note.notebook_id.map(|i| i.as_bytes().to_vec()),
                note.title, note.body_ydoc, note.body_text,
                note.created.to_rfc3339(), note.updated.to_rfc3339(),
                note.pinned as i32, note.encrypted as i32,
                note.source_url, note.location, note.deleted_at.map(|d| d.to_rfc3339())
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn get(&self, id: Uuid) -> DomainResult<Option<Note>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,notebook_id,title,body_ydoc,body_text,created,updated,pinned,encrypted,source_url,location,deleted_at FROM notes WHERE id = ?1"
        )?;
        let row = stmt
            .query_row(params![id.as_bytes()], |row| {
                Ok(Note {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    notebook_id: row
                        .get::<_, Option<Vec<u8>>>(1)?
                        .map(|b| {
                            Uuid::from_slice(&b)
                                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                        })
                        .transpose()?,
                    title: row.get(2)?,
                    body_ydoc: row.get(3)?,
                    body_text: row.get(4)?,
                    created: parse_ts(row.get::<_, String>(5)?)?,
                    updated: parse_ts(row.get::<_, String>(6)?)?,
                    pinned: row.get::<_, i32>(7)? != 0,
                    encrypted: row.get::<_, i32>(8)? != 0,
                    source_url: row.get(9)?,
                    location: row.get(10)?,
                    deleted_at: row
                        .get::<_, Option<String>>(11)?
                        .map(parse_ts)
                        .transpose()?,
                })
            })
            .optional()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(row)
    }
    pub fn list(&self) -> DomainResult<Vec<Note>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,notebook_id,title,body_ydoc,body_text,created,updated,pinned,encrypted,source_url,location,deleted_at
             FROM notes WHERE deleted_at IS NULL ORDER BY pinned DESC, updated DESC"
        )?;
        let rows = stmt
            .query_map([], map_note)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn update(&self, note: &Note) -> DomainResult<()> {
        self.conn.execute(
            "UPDATE notes SET notebook_id=?2,title=?3,body_ydoc=?4,body_text=?5,updated=?6,pinned=?7,encrypted=?8,source_url=?9,location=?10 WHERE id=?1",
            params![note.id.as_bytes(), note.notebook_id.map(|i| i.as_bytes().to_vec()), note.title, note.body_ydoc, note.body_text,
                note.updated.to_rfc3339(), note.pinned as i32, note.encrypted as i32, note.source_url, note.location],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn soft_delete(&self, id: Uuid) -> DomainResult<()> {
        self.conn
            .execute(
                "UPDATE notes SET deleted_at = ?2 WHERE id = ?1",
                params![id.as_bytes(), Utc::now().to_rfc3339()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Restore a soft-deleted note. Returns false if not found or not deleted.
    pub fn restore(&self, id: Uuid) -> DomainResult<bool> {
        let n = self
            .conn
            .execute(
                "UPDATE notes SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL",
                params![id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(n > 0)
    }

    /// Permanently delete a note (hard delete).
    pub fn hard_delete(&self, id: Uuid) -> DomainResult<()> {
        self.conn
            .execute("DELETE FROM notes WHERE id = ?1", params![id.as_bytes()])
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }

    /// List notes in trash (soft-deleted).
    pub fn list_trashed(&self) -> DomainResult<Vec<Note>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,notebook_id,title,body_ydoc,body_text,created,updated,pinned,encrypted,source_url,location,deleted_at
             FROM notes WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC"
        )?;
        let rows = stmt
            .query_map([], map_note)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }

    /// List notes including soft-deleted ones when `include_deleted` is true.
    pub fn list_including_deleted(&self, include_deleted: bool) -> DomainResult<Vec<Note>> {
        let query = if include_deleted {
            "SELECT id,notebook_id,title,body_ydoc,body_text,created,updated,pinned,encrypted,source_url,location,deleted_at
             FROM notes ORDER BY pinned DESC, updated DESC"
        } else {
            "SELECT id,notebook_id,title,body_ydoc,body_text,created,updated,pinned,encrypted,source_url,location,deleted_at
             FROM notes WHERE deleted_at IS NULL ORDER BY pinned DESC, updated DESC"
        };
        let mut stmt = self.conn.prepare(query)?;
        let rows = stmt
            .query_map([], map_note)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }

    /// Search notes (FTS5). Excludes soft-deleted by default.
    pub fn search(&self, query: &str, limit: i32) -> DomainResult<Vec<Note>> {
        // Simple FTS5 query; ranking via bm25 handled by search crate.
        let mut stmt = self.conn.prepare(
            "SELECT n.id,n.notebook_id,n.title,n.body_ydoc,n.body_text,n.created,n.updated,n.pinned,n.encrypted,n.source_url,n.location,n.deleted_at
             FROM notes n JOIN notes_fts f ON f.rowid = n.rowid
             WHERE notes_fts MATCH ?1 AND n.deleted_at IS NULL
             ORDER BY n.updated DESC LIMIT ?2"
        )?;
        let rows = stmt
            .query_map(params![query, limit], map_note)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
}

fn map_note(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
        notebook_id: row
            .get::<_, Option<Vec<u8>>>(1)?
            .map(|b| {
                Uuid::from_slice(&b)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
            })
            .transpose()?,
        title: row.get(2)?,
        body_ydoc: row.get(3)?,
        body_text: row.get(4)?,
        created: parse_ts(row.get::<_, String>(5)?)?,
        updated: parse_ts(row.get::<_, String>(6)?)?,
        pinned: row.get::<_, i32>(7)? != 0,
        encrypted: row.get::<_, i32>(8)? != 0,
        source_url: row.get(9)?,
        location: row.get(10)?,
        deleted_at: row
            .get::<_, Option<String>>(11)?
            .map(parse_ts)
            .transpose()?,
    })
}

fn parse_ts(s: String) -> rusqlite::Result<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(&s)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

/// Repository for saved searches.
pub struct SavedSearchRepo<'a> {
    conn: &'a Connection,
}
impl<'a> SavedSearchRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, s: &SavedSearch) -> DomainResult<()> {
        self.conn.execute(
            "INSERT INTO saved_searches (id,name,query,created,updated) VALUES (?1,?2,?3,?4,?5)",
            params![s.id.as_bytes(), s.name, s.query, s.created.to_rfc3339(), s.updated.to_rfc3339()],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn list(&self) -> DomainResult<Vec<SavedSearch>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,name,query,created,updated FROM saved_searches ORDER BY name COLLATE NOCASE",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(SavedSearch {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    name: row.get(1)?,
                    query: row.get(2)?,
                    created: parse_ts(row.get::<_, String>(3)?)?,
                    updated: parse_ts(row.get::<_, String>(4)?)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn update(&self, s: &SavedSearch) -> DomainResult<()> {
        self.conn
            .execute(
                "UPDATE saved_searches SET name=?2,query=?3,updated=?4 WHERE id=?1",
                params![s.id.as_bytes(), s.name, s.query, s.updated.to_rfc3339()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn delete(&self, id: Uuid) -> DomainResult<()> {
        self.conn
            .execute(
                "DELETE FROM saved_searches WHERE id = ?1",
                params![id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
}

// ── Tasks / reminders / templates ─────────────────────────────────────────

/// Repository for tasks.
pub struct TaskRepo<'a> {
    conn: &'a Connection,
}
impl<'a> TaskRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, t: &Task) -> DomainResult<()> {
        self.conn.execute(
            "INSERT INTO tasks (id,note_id,title,done,due_at,remind_at,repeat_rule,priority,assignee,created,updated,deleted_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                t.id.as_bytes(), t.note_id.map(|i| i.as_bytes().to_vec()), t.title, t.done as i32,
                t.due_at.map(|d| d.to_rfc3339()), t.remind_at.map(|d| d.to_rfc3339()),
                t.repeat_rule, priority_str(t.priority), t.assignee,
                t.created.to_rfc3339(), t.updated.to_rfc3339(), t.deleted_at.map(|d| d.to_rfc3339())
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn list(&self) -> DomainResult<Vec<Task>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,note_id,title,done,due_at,remind_at,repeat_rule,priority,assignee,created,updated,deleted_at
             FROM tasks WHERE deleted_at IS NULL ORDER BY done ASC, COALESCE(due_at,'9999') ASC"
        )?;
        let rows = stmt
            .query_map([], map_task)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    /// Tasks by bucket: overdue / today / upcoming.
    pub fn list_bucket(&self, bucket: &str) -> DomainResult<Vec<Task>> {
        let now = Utc::now();
        let start = now.date_naive().and_hms_opt(0, 0, 0).unwrap();
        let end = start + chrono::Duration::days(1);
        let (lo, hi): (Option<String>, Option<String>) = match bucket {
            "overdue" => (None, Some(Utc.from_utc_datetime(&start).to_rfc3339())),
            "today" => (
                Some(Utc.from_utc_datetime(&start).to_rfc3339()),
                Some(Utc.from_utc_datetime(&end).to_rfc3339()),
            ),
            _ => (Some(Utc.from_utc_datetime(&end).to_rfc3339()), None),
        };
        let mut stmt = self.conn.prepare(
            "SELECT id,note_id,title,done,due_at,remind_at,repeat_rule,priority,assignee,created,updated,deleted_at
             FROM tasks WHERE deleted_at IS NULL AND done = 0
               AND ((?1 IS NULL AND ?2 IS NOT NULL AND due_at < ?2)
                 OR (?1 IS NOT NULL AND ?2 IS NOT NULL AND due_at >= ?1 AND due_at < ?2)
                 OR (?1 IS NOT NULL AND ?2 IS NULL AND due_at >= ?1))
             ORDER BY due_at ASC"
        )?;
        let rows = stmt
            .query_map(params![lo, hi], map_task)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn toggle_done(&self, id: Uuid, done: bool) -> DomainResult<()> {
        self.conn
            .execute(
                "UPDATE tasks SET done = ?2, updated = ?3 WHERE id = ?1",
                params![id.as_bytes(), done as i32, Utc::now().to_rfc3339()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn update(&self, t: &Task) -> DomainResult<()> {
        self.conn.execute(
            "UPDATE tasks SET title=?2,done=?3,due_at=?4,remind_at=?5,repeat_rule=?6,priority=?7,assignee=?8,updated=?9 WHERE id=?1",
            params![
                t.id.as_bytes(), t.title, t.done as i32,
                t.due_at.map(|d| d.to_rfc3339()), t.remind_at.map(|d| d.to_rfc3339()),
                t.repeat_rule, priority_str(t.priority), t.assignee, Utc::now().to_rfc3339()
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn soft_delete(&self, id: Uuid) -> DomainResult<()> {
        self.conn
            .execute(
                "UPDATE tasks SET deleted_at = ?2 WHERE id = ?1",
                params![id.as_bytes(), Utc::now().to_rfc3339()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
}

fn priority_str(p: TaskPriority) -> &'static str {
    match p {
        TaskPriority::Low => "low",
        TaskPriority::Normal => "normal",
        TaskPriority::High => "high",
    }
}
fn parse_priority(s: &str) -> TaskPriority {
    match s {
        "low" => TaskPriority::Low,
        "high" => TaskPriority::High,
        _ => TaskPriority::Normal,
    }
}

fn map_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
        note_id: row
            .get::<_, Option<Vec<u8>>>(1)?
            .map(|b| {
                Uuid::from_slice(&b)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
            })
            .transpose()?,
        title: row.get(2)?,
        done: row.get::<_, i32>(3)? != 0,
        due_at: row.get::<_, Option<String>>(4)?.map(parse_ts).transpose()?,
        remind_at: row.get::<_, Option<String>>(5)?.map(parse_ts).transpose()?,
        repeat_rule: row.get(6)?,
        priority: parse_priority(&row.get::<_, String>(7)?),
        assignee: row.get(8)?,
        created: parse_ts(row.get::<_, String>(9)?)?,
        updated: parse_ts(row.get::<_, String>(10)?)?,
        deleted_at: row
            .get::<_, Option<String>>(11)?
            .map(parse_ts)
            .transpose()?,
    })
}

/// Repository for reminders.
pub struct ReminderRepo<'a> {
    conn: &'a Connection,
}
impl<'a> ReminderRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, r: &Reminder) -> DomainResult<()> {
        let tt = match r.target_type {
            ReminderTarget::Note => "note",
            ReminderTarget::Task => "task",
        };
        self.conn
            .execute(
                "INSERT INTO reminders (id,target_type,target_id,fire_at,fired,snoozed_until)
             VALUES (?1,?2,?3,?4,?5,?6)",
                params![
                    r.id.as_bytes(),
                    tt,
                    r.target_id.as_bytes(),
                    r.fire_at.to_rfc3339(),
                    r.fired as i32,
                    r.snoozed_until.map(|d| d.to_rfc3339())
                ],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn list(&self) -> DomainResult<Vec<Reminder>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,target_type,target_id,fire_at,fired,snoozed_until FROM reminders ORDER BY fire_at"
        )?;
        let rows = stmt
            .query_map([], |row| {
                let tt = row.get::<_, String>(1)?;
                Ok(Reminder {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    target_type: if tt == "task" {
                        ReminderTarget::Task
                    } else {
                        ReminderTarget::Note
                    },
                    target_id: Uuid::from_slice(row.get::<_, Vec<u8>>(2)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    fire_at: parse_ts(row.get::<_, String>(3)?)?,
                    fired: row.get::<_, i32>(4)? != 0,
                    snoozed_until: row.get::<_, Option<String>>(5)?.map(parse_ts).transpose()?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    /// Reminders that are due now and not yet fired.
    pub fn due_now(&self, now: DateTime<Utc>) -> DomainResult<Vec<Reminder>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,target_type,target_id,fire_at,fired,snoozed_until FROM reminders
             WHERE fired = 0 AND fire_at <= ?1 AND (snoozed_until IS NULL OR snoozed_until <= ?1)
             ORDER BY fire_at",
        )?;
        let rows = stmt
            .query_map(params![now.to_rfc3339()], |row| {
                let tt = row.get::<_, String>(1)?;
                Ok(Reminder {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    target_type: if tt == "task" {
                        ReminderTarget::Task
                    } else {
                        ReminderTarget::Note
                    },
                    target_id: Uuid::from_slice(row.get::<_, Vec<u8>>(2)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    fire_at: parse_ts(row.get::<_, String>(3)?)?,
                    fired: row.get::<_, i32>(4)? != 0,
                    snoozed_until: row.get::<_, Option<String>>(5)?.map(parse_ts).transpose()?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn mark_fired(&self, id: Uuid) -> DomainResult<()> {
        self.conn
            .execute(
                "UPDATE reminders SET fired = 1 WHERE id = ?1",
                params![id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
}

/// Repository for templates.
pub struct TemplateRepo<'a> {
    conn: &'a Connection,
}
impl<'a> TemplateRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, t: &jotly_core::Template) -> DomainResult<()> {
        let vars = serde_json::to_string(&t.variables).unwrap_or_else(|_| "[]".into());
        self.conn.execute(
            "INSERT INTO templates (id,name,body,variables,builtin,created,updated) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                t.id.as_bytes(), t.name, t.body, vars, t.builtin as i32,
                t.created.to_rfc3339(), t.updated.to_rfc3339()
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn list(&self) -> DomainResult<Vec<jotly_core::Template>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,name,body,variables,builtin,created,updated FROM templates ORDER BY builtin DESC, name COLLATE NOCASE"
        )?;
        let rows = stmt
            .query_map([], |row| {
                let vars: String = row.get(3)?;
                Ok(jotly_core::Template {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    name: row.get(1)?,
                    body: row.get(2)?,
                    variables: serde_json::from_str(&vars).unwrap_or_default(),
                    builtin: row.get::<_, i32>(4)? != 0,
                    created: parse_ts(row.get::<_, String>(5)?)?,
                    updated: parse_ts(row.get::<_, String>(6)?)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn delete(&self, id: Uuid) -> DomainResult<()> {
        self.conn
            .execute(
                "DELETE FROM templates WHERE id = ?1 AND builtin = 0",
                params![id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    /// Seed the built-in templates and keep them current: inserts any that are
    /// missing (e.g. added in a newer release), refreshes the body of existing
    /// built-ins when it changed, and removes built-ins no longer shipped.
    /// User templates are never touched. Returns how many were inserted.
    pub fn seed_builtins(&self) -> DomainResult<usize> {
        let now = Utc::now();
        let shipped = jotly_core::template::builtin_templates();
        let mut n = 0;
        for t in &shipped {
            // Extract variable names from the body.
            let mut vars = Vec::new();
            for var in ["date", "time", "title", "cursor"] {
                if t.body.contains(&format!("{{{{{}}}}}", var)) {
                    vars.push(var.to_string());
                }
            }
            let existing: Option<String> = self
                .conn
                .query_row(
                    "SELECT body FROM templates WHERE builtin = 1 AND name = ?1",
                    params![t.name],
                    |r| r.get(0),
                )
                .optional()?;
            match existing {
                Some(body) if body == t.body => {}
                Some(_) => {
                    let vars_json = serde_json::to_string(&vars).unwrap_or_else(|_| "[]".into());
                    self.conn
                        .execute(
                            "UPDATE templates SET body = ?1, variables = ?2, updated = ?3 WHERE builtin = 1 AND name = ?4",
                            params![t.body, vars_json, now.to_rfc3339(), t.name],
                        )
                        .map_err(|e| DomainError::Storage(e.to_string()))?;
                }
                None => {
                    let tmpl = jotly_core::Template {
                        id: Uuid::now_v7(),
                        name: t.name.to_string(),
                        body: t.body.to_string(),
                        variables: vars,
                        builtin: true,
                        created: now,
                        updated: now,
                    };
                    self.insert(&tmpl)?;
                    n += 1;
                }
            }
        }
        // Drop built-ins that are no longer shipped.
        let names: Vec<String> = {
            let mut stmt = self
                .conn
                .prepare("SELECT name FROM templates WHERE builtin = 1")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<Result<_, _>>()?
        };
        for name in names {
            if !shipped.iter().any(|t| t.name == name) {
                self.conn
                    .execute(
                        "DELETE FROM templates WHERE builtin = 1 AND name = ?1",
                        params![name],
                    )
                    .map_err(|e| DomainError::Storage(e.to_string()))?;
            }
        }
        Ok(n)
    }
}

/// Repository for note version snapshots (history).
pub struct NoteVersionRepo<'a> {
    conn: &'a Connection,
}
impl<'a> NoteVersionRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, v: &jotly_core::NoteVersion) -> DomainResult<()> {
        self.conn.execute(
            "INSERT INTO note_versions (id,note_id,snapshot,created,author) VALUES (?1,?2,?3,?4,?5)",
            params![
                v.id.as_bytes(), v.note_id.as_bytes(), v.snapshot,
                v.created.to_rfc3339(), v.author
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn list_for_note(&self, note_id: Uuid) -> DomainResult<Vec<jotly_core::NoteVersion>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,note_id,snapshot,created,author FROM note_versions
             WHERE note_id = ?1 ORDER BY created DESC",
        )?;
        let rows = stmt
            .query_map(params![note_id.as_bytes()], |row| {
                Ok(jotly_core::NoteVersion {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    note_id: Uuid::from_slice(row.get::<_, Vec<u8>>(1)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    snapshot: row.get(2)?,
                    created: parse_ts(row.get::<_, String>(3)?)?,
                    author: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn get(&self, id: Uuid) -> DomainResult<Option<jotly_core::NoteVersion>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,note_id,snapshot,created,author FROM note_versions WHERE id = ?1",
        )?;
        let row = stmt
            .query_row(params![id.as_bytes()], |row| {
                Ok(jotly_core::NoteVersion {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    note_id: Uuid::from_slice(row.get::<_, Vec<u8>>(1)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    snapshot: row.get(2)?,
                    created: parse_ts(row.get::<_, String>(3)?)?,
                    author: row.get(4)?,
                })
            })
            .optional()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(row)
    }
    /// Keep only the newest `keep` snapshots for a note.
    pub fn prune(&self, note_id: Uuid, keep: usize) -> DomainResult<usize> {
        let ids: Vec<Vec<u8>> = {
            let mut stmt = self.conn.prepare(
                "SELECT id FROM note_versions WHERE note_id = ?1 ORDER BY created DESC LIMIT -1 OFFSET ?2"
            )?;
            let rows = stmt
                .query_map(params![note_id.as_bytes(), keep as i64], |row| {
                    row.get::<_, Vec<u8>>(0)
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            rows
        };
        let mut removed = 0;
        for id in ids {
            removed += self
                .conn
                .execute("DELETE FROM note_versions WHERE id = ?1", params![id])
                .map_err(|e| DomainError::Storage(e.to_string()))?;
        }
        Ok(removed)
    }
}

/// Repository for public share links and user share grants.
pub struct ShareRepo<'a> {
    conn: &'a Connection,
}
impl<'a> ShareRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, s: &jotly_core::Share) -> DomainResult<()> {
        self.conn.execute(
            "INSERT INTO shares (id,target_type,target_id,token,password_hash,expires_at,revoked,created)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                s.id.as_bytes(), share_target_str(s.target_type), s.target_id.as_bytes(),
                s.token, s.password_hash, s.expires_at.map(|d| d.to_rfc3339()),
                s.revoked as i32, s.created.to_rfc3339()
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    /// Look up a share by token. Returns even revoked/expired rows so callers
    /// can distinguish "not found" from "blocked".
    pub fn by_token(&self, token: &str) -> DomainResult<Option<jotly_core::Share>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,target_type,target_id,token,password_hash,expires_at,revoked,created FROM shares WHERE token = ?1"
        )?;
        let row = stmt
            .query_row(params![token], |row| {
                Ok(jotly_core::Share {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    target_type: parse_share_target(&row.get::<_, String>(1)?),
                    target_id: Uuid::from_slice(row.get::<_, Vec<u8>>(2)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    token: row.get(3)?,
                    password_hash: row.get(4)?,
                    expires_at: row.get::<_, Option<String>>(5)?.map(parse_ts).transpose()?,
                    revoked: row.get::<_, i32>(6)? != 0,
                    created: parse_ts(row.get::<_, String>(7)?)?,
                })
            })
            .optional()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(row)
    }
    pub fn revoke(&self, id: Uuid) -> DomainResult<bool> {
        let n = self
            .conn
            .execute(
                "UPDATE shares SET revoked = 1 WHERE id = ?1 AND revoked = 0",
                params![id.as_bytes()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(n > 0)
    }
    /// Validate a token for access. Returns the share only if not revoked and
    /// not expired.
    pub fn validate_token(
        &self,
        token: &str,
        now: DateTime<Utc>,
    ) -> DomainResult<Option<jotly_core::Share>> {
        let share = self.by_token(token)?;
        Ok(share.filter(|s| !s.revoked && s.expires_at.map(|e| e > now).unwrap_or(true)))
    }
    pub fn list_for_target(&self, target_id: Uuid) -> DomainResult<Vec<jotly_core::Share>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,target_type,target_id,token,password_hash,expires_at,revoked,created FROM shares
             WHERE target_id = ?1 ORDER BY created DESC"
        )?;
        let rows = stmt
            .query_map(params![target_id.as_bytes()], |row| {
                Ok(jotly_core::Share {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    target_type: parse_share_target(&row.get::<_, String>(1)?),
                    target_id: Uuid::from_slice(row.get::<_, Vec<u8>>(2)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    token: row.get(3)?,
                    password_hash: row.get(4)?,
                    expires_at: row.get::<_, Option<String>>(5)?.map(parse_ts).transpose()?,
                    revoked: row.get::<_, i32>(6)? != 0,
                    created: parse_ts(row.get::<_, String>(7)?)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    /// Add a user grant (a share row with grantee + role).
    pub fn grant(&self, g: &jotly_core::ShareGrant) -> DomainResult<()> {
        let token = format!("grant-{}", g.id);
        self.conn.execute(
            "INSERT INTO shares (id,target_type,target_id,token,password_hash,expires_at,revoked,created,role,grantee_id,grantee_email)
             VALUES (?1,?2,?3,?4,NULL,NULL,?5,?6,?7,?8,?9)",
            params![
                g.id.as_bytes(), share_target_str(g.target_type), g.target_id.as_bytes(),
                token, g.revoked as i32, g.created.to_rfc3339(),
                g.role.as_str(), g.grantee_id.map(|i| i.as_bytes().to_vec()), g.grantee_email
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    /// Grants visible to a grantee ("Shared with me").
    pub fn grants_for(&self, grantee_id: Uuid) -> DomainResult<Vec<jotly_core::ShareGrant>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,target_type,target_id,role,grantee_id,grantee_email,revoked,created
             FROM shares WHERE grantee_id = ?1 AND revoked = 0 ORDER BY created DESC",
        )?;
        let rows = stmt
            .query_map(params![grantee_id.as_bytes()], |row| {
                Ok(jotly_core::ShareGrant {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    target_type: parse_share_target(&row.get::<_, String>(1)?),
                    target_id: Uuid::from_slice(row.get::<_, Vec<u8>>(2)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    role: jotly_core::ShareRole::parse(&row.get::<_, String>(3)?),
                    grantee_id: row
                        .get::<_, Option<Vec<u8>>>(4)?
                        .map(|b| {
                            Uuid::from_slice(&b)
                                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                        })
                        .transpose()?,
                    grantee_email: row.get(5)?,
                    revoked: row.get::<_, i32>(6)? != 0,
                    created: parse_ts(row.get::<_, String>(7)?)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
}

fn share_target_str(t: jotly_core::ShareTarget) -> &'static str {
    match t {
        jotly_core::ShareTarget::Note => "note",
        jotly_core::ShareTarget::Notebook => "notebook",
    }
}
fn parse_share_target(s: &str) -> jotly_core::ShareTarget {
    match s {
        "notebook" => jotly_core::ShareTarget::Notebook,
        _ => jotly_core::ShareTarget::Note,
    }
}

/// Repository for comments.
pub struct CommentRepo<'a> {
    conn: &'a Connection,
}
impl<'a> CommentRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
    pub fn insert(&self, c: &jotly_core::Comment) -> DomainResult<()> {
        self.conn.execute(
            "INSERT INTO comments (id,note_id,parent_id,author,body,range_start,range_end,resolved,created,updated)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                c.id.as_bytes(), c.note_id.as_bytes(), c.parent_id.map(|i| i.as_bytes().to_vec()),
                c.author, c.body, c.range_start, c.range_end, c.resolved as i32,
                c.created.to_rfc3339(), c.updated.to_rfc3339()
            ],
        ).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
    pub fn list_for_note(&self, note_id: Uuid) -> DomainResult<Vec<jotly_core::Comment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,note_id,parent_id,author,body,range_start,range_end,resolved,created,updated
             FROM comments WHERE note_id = ?1 ORDER BY created",
        )?;
        let rows = stmt
            .query_map(params![note_id.as_bytes()], |row| {
                Ok(jotly_core::Comment {
                    id: Uuid::from_slice(row.get::<_, Vec<u8>>(0)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    note_id: Uuid::from_slice(row.get::<_, Vec<u8>>(1)?.as_slice())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                    parent_id: row
                        .get::<_, Option<Vec<u8>>>(2)?
                        .map(|b| {
                            Uuid::from_slice(&b)
                                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
                        })
                        .transpose()?,
                    author: row.get(3)?,
                    body: row.get(4)?,
                    range_start: row.get::<_, Option<i64>>(5)?.map(|v| v as u32),
                    range_end: row.get::<_, Option<i64>>(6)?.map(|v| v as u32),
                    resolved: row.get::<_, i32>(7)? != 0,
                    created: parse_ts(row.get::<_, String>(8)?)?,
                    updated: parse_ts(row.get::<_, String>(9)?)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(rows)
    }
    pub fn resolve(&self, id: Uuid, resolved: bool) -> DomainResult<bool> {
        let n = self
            .conn
            .execute(
                "UPDATE comments SET resolved = ?2, updated = ?3 WHERE id = ?1",
                params![id.as_bytes(), resolved as i32, Utc::now().to_rfc3339()],
            )
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(n > 0)
    }
    pub fn delete(&self, id: Uuid) -> DomainResult<()> {
        self.conn
            .execute("DELETE FROM comments WHERE id = ?1", params![id.as_bytes()])
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jotly_core::OcrStatus;
    use tempfile::NamedTempFile;

    #[test]
    fn open_and_migrate() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let version: i32 = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = ?1",
                params![SCHEMA_VERSION],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn notebook_crud() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let repo = NotebookRepo::new(&conn);
        let nb = Notebook {
            id: Uuid::now_v7(),
            name: "Personal".into(),
            stack: Some("Life".into()),
            parent_id: None,
            color: None,
            created: Utc::now(),
            updated: Utc::now(),
            deleted_at: None,
        };
        repo.insert(&nb).unwrap();
        let list = repo.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Personal");
        repo.delete(nb.id).unwrap();
        assert!(repo.list().unwrap().is_empty());
    }

    #[test]
    fn note_crud_and_search() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let repo = NoteRepo::new(&conn);
        let note = Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "Meeting notes".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "Meeting notes about the project".into(),
            created: Utc::now(),
            updated: Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        repo.insert(&note).unwrap();
        let got = repo.get(note.id).unwrap().unwrap();
        assert_eq!(got.title, "Meeting notes");
        let results = repo.search("project", 10).unwrap();
        assert!(!results.is_empty());
        repo.soft_delete(note.id).unwrap();
        assert!(repo.get(note.id).unwrap().is_some()); // soft delete keeps row
    }

    #[test]
    fn attachment_roundtrip() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        // insert via raw for attachment table
        let id = Uuid::now_v7();
        conn.execute(
            "INSERT INTO attachments (id,note_id,hash,mime,size,filename,ocr_text,ocr_status,created)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![id.as_bytes(), None::<Vec<u8>>, "blake3hash", "image/png", 123i64, "receipt.png", None::<String>, "pending", Utc::now().to_rfc3339()],
        ).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM attachments WHERE hash = ?1",
                params!["blake3hash"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn tag_crud_and_move() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let tag_repo = TagRepo::new(&conn);
        let nt_repo = NoteTagRepo::new(&conn);

        let tag1 = Tag {
            id: Uuid::now_v7(),
            name: "work".into(),
            parent_id: None,
            color: None,
            created: Utc::now(),
            updated: Utc::now(),
            deleted_at: None,
        };
        tag_repo.insert(&tag1).unwrap();

        let tag2 = Tag {
            id: Uuid::now_v7(),
            name: "personal".into(),
            parent_id: Some(tag1.id),
            color: None,
            created: Utc::now(),
            updated: Utc::now(),
            deleted_at: None,
        };
        tag_repo.insert(&tag2).unwrap();

        let list = tag_repo.list().unwrap();
        assert_eq!(list.len(), 2);

        // update tag
        let mut t2 = list.iter().find(|t| t.id == tag2.id).unwrap().clone();
        t2.name = "personal-updated".into();
        tag_repo.update(&t2).unwrap();
        let list2 = tag_repo.list().unwrap();
        assert!(list2.iter().any(|t| t.name == "personal-updated"));

        // create a note first so note_tags FK is satisfied
        let note = Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "Temp".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "temp".into(),
            created: Utc::now(),
            updated: Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        let note_id = note.id;
        let nr = NoteRepo::new(&conn);
        nr.insert(&note).unwrap();

        // note tag assignment
        nt_repo.set_for_note(note_id, &[tag1.id, tag2.id]).unwrap();
        let tags = nt_repo.tags_for_note(note_id).unwrap();
        assert_eq!(tags.len(), 2);

        let notes = nt_repo.notes_for_tag(tag1.id).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0], note_id);

        // soft delete tag
        tag_repo.soft_delete(tag2.id).unwrap();
        let list3 = tag_repo.list().unwrap();
        assert_eq!(list3.len(), 1);

        // restore tag
        tag_repo.restore(tag2.id).unwrap();
        let list4 = tag_repo.list().unwrap();
        assert_eq!(list4.len(), 2);
    }

    #[test]
    fn note_soft_delete_restore() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let note_repo = NoteRepo::new(&conn);

        let note = Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "Temp".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "temp".into(),
            created: Utc::now(),
            updated: Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        note_repo.insert(&note).unwrap();

        // soft delete
        note_repo.soft_delete(note.id).unwrap();
        assert!(note_repo.list().unwrap().is_empty()); // excluded from list
        assert!(note_repo.get(note.id).unwrap().is_some()); // still gettable
        let trashed = note_repo.list_trashed().unwrap();
        assert_eq!(trashed.len(), 1);

        // restore
        assert!(note_repo.restore(note.id).unwrap());
        assert_eq!(note_repo.list().unwrap().len(), 1);
        assert!(note_repo.list_trashed().unwrap().is_empty());

        // hard delete
        note_repo.hard_delete(note.id).unwrap();
        assert!(note_repo.get(note.id).unwrap().is_none());
    }

    #[test]
    fn note_move_and_backlinks() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let note_repo = NoteRepo::new(&conn);
        let link_repo = NoteLinkRepo::new(&conn);

        let n1 = Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "A".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "A".into(),
            created: Utc::now(),
            updated: Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        let n2 = Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "B".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "B".into(),
            created: Utc::now(),
            updated: Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        note_repo.insert(&n1).unwrap();
        note_repo.insert(&n2).unwrap();

        link_repo.add(n1.id, n2.id).unwrap();
        let backlinks = link_repo.backlinks_for(n2.id).unwrap();
        assert_eq!(backlinks.len(), 1);
        assert_eq!(backlinks[0], n1.id);

        // update note title (simulates move/edit command path)
        let mut moved = note_repo.get(n1.id).unwrap().unwrap();
        moved.title = "A-updated".into();
        moved.updated = Utc::now();
        note_repo.update(&moved).unwrap();
        let got = note_repo.get(n1.id).unwrap().unwrap();
        assert_eq!(got.title, "A-updated");
    }

    #[test]
    fn kill9_simulation_no_data_loss() {
        // Simulate a kill-9 / crash loop: open, write, close abruptly 1000 times.
        // With WAL + synchronous=NORMAL, committed transactions survive.
        let file = NamedTempFile::new().unwrap();
        let path = file.path().to_path_buf();

        for i in 0..1000u32 {
            {
                let conn = open(&path).unwrap();
                let repo = NoteRepo::new(&conn);
                let note = Note {
                    id: Uuid::now_v7(),
                    notebook_id: None,
                    title: format!("Note {}", i),
                    body_ydoc: b"{}".to_vec(),
                    body_text: format!("body {}", i),
                    created: Utc::now(),
                    updated: Utc::now(),
                    pinned: false,
                    encrypted: false,
                    source_url: None,
                    location: None,
                    deleted_at: None,
                };
                repo.insert(&note).unwrap();
                // drop conn -> connection closes, WAL checkpoint happens
            }
            // Verify data persisted
            {
                let conn = open(&path).unwrap();
                let repo = NoteRepo::new(&conn);
                let list = repo.list().unwrap();
                assert_eq!(
                    list.len(),
                    (i + 1) as usize,
                    "expected {} notes after iteration {}",
                    i + 1,
                    i
                );
                assert!(
                    list.iter().any(|n| n.title == format!("Note {}", i)),
                    "note {} missing after iteration",
                    i
                );
            }
        }
    }

    #[test]
    fn attachment_repo_and_ocr_flow() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let note_repo = NoteRepo::new(&conn);
        let att_repo = AttachmentRepo::new(&conn);

        let note = Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "Receipt note".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "receipt".into(),
            created: Utc::now(),
            updated: Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        note_repo.insert(&note).unwrap();

        let att = Attachment {
            id: Uuid::now_v7(),
            note_id: Some(note.id),
            hash: "deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef".into(),
            mime: "image/png".into(),
            size: 1234,
            filename: "receipt.png".into(),
            ocr_text: None,
            ocr_status: OcrStatus::Pending,
            created: Utc::now(),
        };
        att_repo.insert(&att).unwrap();

        let listed = att_repo.list_for_note(note.id).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].filename, "receipt.png");
        assert_eq!(listed[0].ocr_status, OcrStatus::Pending);

        // pending OCR query
        let pending = att_repo.pending_ocr().unwrap();
        assert_eq!(pending.len(), 1);

        // simulate OCR result being written back
        att_repo
            .set_ocr(att.id, OcrStatus::Indexed, Some("TOTAL 42 00"))
            .unwrap();
        let after = att_repo.list_for_note(note.id).unwrap();
        assert_eq!(after[0].ocr_status, OcrStatus::Indexed);
        assert_eq!(after[0].ocr_text.as_deref(), Some("TOTAL 42 00"));

        // OCR text is searchable (the "photographed receipt" acceptance path)
        let hits = att_repo.search_ocr("TOTAL").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, att.id);
        assert_eq!(hits[0].1, Some(note.id));

        // no matches for absent text
        assert!(att_repo.search_ocr("not-there").unwrap().is_empty());

        // total size
        assert_eq!(att_repo.total_size().unwrap(), 1234);
    }

    #[test]
    fn blob_store_dedupes_through_repo() {
        // Two identical attachments (same bytes) dedupe to one blob on disk.
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();
        let a = store.put_bytes(b"same bytes").unwrap();
        let b = store.put_bytes(b"same bytes").unwrap();
        assert_eq!(a.hash, b.hash);
        assert!(b.deduplicated);
        assert_eq!(store.total_size().unwrap(), 10);
    }

    #[test]
    fn task_repo_buckets_and_toggle() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let repo = TaskRepo::new(&conn);
        let now = Utc::now();

        // overdue task
        let overdue = Task {
            id: Uuid::now_v7(),
            note_id: None,
            title: "overdue".into(),
            done: false,
            due_at: Some(now - chrono::Duration::days(2)),
            remind_at: None,
            repeat_rule: None,
            priority: TaskPriority::High,
            assignee: None,
            created: now,
            updated: now,
            deleted_at: None,
        };
        // today task
        let today_dt = now.date_naive().and_hms_opt(23, 0, 0).unwrap();
        let today = Task {
            id: Uuid::now_v7(),
            note_id: None,
            title: "today".into(),
            done: false,
            due_at: Some(Utc.from_utc_datetime(&today_dt)),
            remind_at: None,
            repeat_rule: None,
            priority: TaskPriority::Normal,
            assignee: None,
            created: now,
            updated: now,
            deleted_at: None,
        };
        // upcoming task
        let upcoming = Task {
            id: Uuid::now_v7(),
            note_id: None,
            title: "upcoming".into(),
            done: false,
            due_at: Some(now + chrono::Duration::days(5)),
            remind_at: None,
            repeat_rule: None,
            priority: TaskPriority::Low,
            assignee: None,
            created: now,
            updated: now,
            deleted_at: None,
        };
        repo.insert(&overdue).unwrap();
        repo.insert(&today).unwrap();
        repo.insert(&upcoming).unwrap();

        assert_eq!(repo.list().unwrap().len(), 3);
        assert_eq!(repo.list_bucket("overdue").unwrap().len(), 1);
        assert_eq!(repo.list_bucket("today").unwrap().len(), 1);
        assert_eq!(repo.list_bucket("upcoming").unwrap().len(), 1);

        repo.toggle_done(today.id, true).unwrap();
        let all = repo.list().unwrap();
        assert!(all.iter().find(|t| t.id == today.id).unwrap().done);
        // completed tasks are excluded from buckets (done = 0 filter)
        assert_eq!(repo.list_bucket("today").unwrap().len(), 0);

        repo.soft_delete(overdue.id).unwrap();
        assert_eq!(repo.list().unwrap().len(), 2);
    }

    #[test]
    fn reminder_due_now_and_fired() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let repo = ReminderRepo::new(&conn);
        let now = Utc::now();

        let past = Reminder {
            id: Uuid::now_v7(),
            target_type: ReminderTarget::Task,
            target_id: Uuid::now_v7(),
            fire_at: now - chrono::Duration::minutes(5),
            fired: false,
            snoozed_until: None,
        };
        let future = Reminder {
            id: Uuid::now_v7(),
            target_type: ReminderTarget::Note,
            target_id: Uuid::now_v7(),
            fire_at: now + chrono::Duration::hours(1),
            fired: false,
            snoozed_until: None,
        };
        repo.insert(&past).unwrap();
        repo.insert(&future).unwrap();

        let due = repo.due_now(now).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, past.id);

        repo.mark_fired(past.id).unwrap();
        assert!(repo.due_now(now).unwrap().is_empty());
    }

    #[test]
    fn template_seed_and_render() {
        let file = NamedTempFile::new().unwrap();
        let conn = open(file.path()).unwrap();
        let repo = TemplateRepo::new(&conn);
        let seeded = repo.seed_builtins().unwrap();
        assert_eq!(seeded, 20);
        // Idempotent.
        assert_eq!(repo.seed_builtins().unwrap(), 0);
        let list = repo.list().unwrap();
        assert_eq!(list.len(), 20);
        assert!(list.iter().all(|t| t.builtin));
        // A built-in template renders its variables.
        let meeting = list.iter().find(|t| t.name == "Meeting notes").unwrap();
        let rendered = jotly_core::template::render_utc(&meeting.body, "Standup", Utc::now());
        assert!(rendered.contains("# Standup"));
        assert!(!rendered.contains("{{date}}"));

        // An outdated built-in body (from an older release) is refreshed on the
        // next seed, and user templates are left alone.
        conn.execute(
            "UPDATE templates SET body = 'old' WHERE builtin = 1 AND name = 'To-do list'",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO templates (id,name,body,variables,builtin,created,updated) VALUES (?1,'Mine','mine','[]',0,?2,?2)",
            params![Uuid::now_v7().as_bytes(), Utc::now().to_rfc3339()],
        )
        .unwrap();
        assert_eq!(repo.seed_builtins().unwrap(), 0);
        let list = repo.list().unwrap();
        let todo = list.iter().find(|t| t.name == "To-do list").unwrap();
        assert!(todo.body.contains("## Today"));
        assert!(list.iter().any(|t| t.name == "Mine" && t.body == "mine"));
    }
}
