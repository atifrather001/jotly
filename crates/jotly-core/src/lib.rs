//! Domain model types shared across Jotly crates.
//!
//! All IDs are UUIDv7. Timestamps use chrono::DateTime<Utc>.

pub mod rrule;
pub mod sanitize;
pub mod template;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A universally unique identifier for any entity in Jotly.
pub type EntityId = Uuid;

/// A notebook, optionally nested inside a stack (one level of grouping).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Notebook {
    pub id: EntityId,
    pub name: String,
    /// Optional stack name. One level only.
    pub stack: Option<String>,
    pub parent_id: Option<EntityId>,
    pub color: Option<String>,
    pub created: chrono::DateTime<chrono::Utc>,
    pub updated: chrono::DateTime<chrono::Utc>,
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// A tag, optionally nested (parent/child).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tag {
    pub id: EntityId,
    pub name: String,
    pub parent_id: Option<EntityId>,
    pub color: Option<String>,
    pub created: chrono::DateTime<chrono::Utc>,
    pub updated: chrono::DateTime<chrono::Utc>,
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// A note. Body is stored as a Yjs-encoded doc (body_ydoc) plus a plain-text
/// extract (body_text) for search/indexing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Note {
    pub id: EntityId,
    pub notebook_id: Option<EntityId>,
    pub title: String,
    pub body_ydoc: Vec<u8>,
    pub body_text: String,
    pub created: chrono::DateTime<chrono::Utc>,
    pub updated: chrono::DateTime<chrono::Utc>,
    pub pinned: bool,
    pub encrypted: bool,
    pub source_url: Option<String>,
    pub location: Option<String>,
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Link between two notes ([[-style wikilink]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoteLink {
    pub from_note: EntityId,
    pub to_note: EntityId,
    pub created: chrono::DateTime<chrono::Utc>,
}

/// Join table for many-to-many note/tag assignment.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoteTag {
    pub note_id: EntityId,
    pub tag_id: EntityId,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    pub id: EntityId,
    pub note_id: Option<EntityId>,
    pub hash: String,              // BLAKE3 content address
    pub mime: String,
    pub size: u64,
    pub filename: String,
    pub ocr_text: Option<String>,
    pub ocr_status: OcrStatus,
    pub created: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum OcrStatus {
    Pending,
    Indexed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Task {
    pub id: EntityId,
    pub note_id: Option<EntityId>,
    pub title: String,
    pub done: bool,
    pub due_at: Option<chrono::DateTime<chrono::Utc>>,
    pub remind_at: Option<chrono::DateTime<chrono::Utc>>,
    pub repeat_rule: Option<String>, // RRULE
    pub priority: TaskPriority,
    pub assignee: Option<String>,
    pub created: chrono::DateTime<chrono::Utc>,
    pub updated: chrono::DateTime<chrono::Utc>,
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskPriority {
    Low,
    Normal,
    High,
}

impl Default for TaskPriority {
    fn default() -> Self { TaskPriority::Normal }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reminder {
    pub id: EntityId,
    pub target_type: ReminderTarget, // Note or Task
    pub target_id: EntityId,
    pub fire_at: chrono::DateTime<chrono::Utc>,
    pub fired: bool,
    pub snoozed_until: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ReminderTarget {
    Note,
    Task,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoteVersion {
    pub id: EntityId,
    pub note_id: EntityId,
    pub snapshot: Vec<u8>, // Yjs doc snapshot
    pub created: chrono::DateTime<chrono::Utc>,
    pub author: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedSearch {
    pub id: EntityId,
    pub name: String,
    pub query: String,
    pub created: chrono::DateTime<chrono::Utc>,
    pub updated: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Template {
    pub id: EntityId,
    pub name: String,
    pub body: String, // ProseMirror JSON or Markdown
    pub variables: Vec<String>,
    pub builtin: bool,
    pub created: chrono::DateTime<chrono::Utc>,
    pub updated: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Share {
    pub id: EntityId,
    pub target_type: ShareTarget, // Note or Notebook
    pub target_id: EntityId,
    pub token: String,       // public read-only link token
    pub password_hash: Option<String>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub revoked: bool,
    pub created: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ShareTarget {
    Note,
    Notebook,
}

/// Permission level for a share.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShareRole {
    /// Read-only.
    View,
    /// Read + comment.
    Comment,
    /// Read + comment + edit.
    Edit,
}

impl ShareRole {
    pub fn can_comment(&self) -> bool {
        matches!(self, ShareRole::Comment | ShareRole::Edit)
    }
    pub fn can_edit(&self) -> bool {
        matches!(self, ShareRole::Edit)
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            ShareRole::View => "view",
            ShareRole::Comment => "comment",
            ShareRole::Edit => "edit",
        }
    }
    pub fn parse(s: &str) -> ShareRole {
        match s {
            "edit" => ShareRole::Edit,
            "comment" => ShareRole::Comment,
            _ => ShareRole::View,
        }
    }
}

/// A share grant to a specific user (as opposed to a public link).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShareGrant {
    pub id: EntityId,
    pub target_type: ShareTarget,
    pub target_id: EntityId,
    /// Grantee (Jotly user id) or email for a pending invitation.
    pub grantee_id: Option<EntityId>,
    pub grantee_email: Option<String>,
    pub role: ShareRole,
    pub created: chrono::DateTime<chrono::Utc>,
    pub revoked: bool,
}

/// A comment anchored to a character range in a note.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Comment {
    pub id: EntityId,
    pub note_id: EntityId,
    /// Threading: replies point at the parent comment.
    pub parent_id: Option<EntityId>,
    pub author: String,
    pub body: String,
    /// Character range in the note body (may be empty for a general comment).
    pub range_start: Option<u32>,
    pub range_end: Option<u32>,
    pub resolved: bool,
    pub created: chrono::DateTime<chrono::Utc>,
    pub updated: chrono::DateTime<chrono::Utc>,
}

/// Ephemeral presence for co-editing (Yjs awareness-like).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Presence {
    pub note_id: EntityId,
    pub client_id: u64,
    pub user_name: String,
    pub color: String,
    /// Caret offset in the note body.
    pub cursor: u32,
    pub last_seen_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncState {
    pub id: EntityId,
    pub entity_type: String,
    pub entity_id: EntityId,
    pub version_vector: String, // JSON encoded
    pub last_sync: Option<chrono::DateTime<chrono::Utc>>,
    pub pending: bool,
}

/// Business rule errors.
#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid: {0}")]
    Invalid(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("encryption required: {0}")]
    EncryptionRequired(String),
    #[error("storage: {0}")]
    Storage(String),
}

pub type DomainResult<T> = Result<T, DomainError>;

impl From<rusqlite::Error> for DomainError {
    fn from(e: rusqlite::Error) -> Self {
        DomainError::Storage(e.to_string())
    }
}

impl From<serde_json::Error> for DomainError {
    fn from(e: serde_json::Error) -> Self {
        DomainError::Storage(e.to_string())
    }
}

/// Business rule validation for notebooks.
pub mod notebook {
    use super::*;

    /// Validate a notebook name.
    pub fn validate_name(name: &str) -> DomainResult<()> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(DomainError::Invalid("notebook name cannot be empty".into()));
        }
        if trimmed.len() > 100 {
            return Err(DomainError::Invalid("notebook name too long (max 100 chars)".into()));
        }
        Ok(())
    }
}

/// Business rule validation for notes.
pub mod note {
    use super::*;

    /// Validate a note title.
    pub fn validate_title(title: &str) -> DomainResult<()> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(DomainError::Invalid("note title cannot be empty".into()));
        }
        if trimmed.len() > 200 {
            return Err(DomainError::Invalid("note title too long (max 200 chars)".into()));
        }
        Ok(())
    }

    /// Validate a note can be moved to a notebook (no circular reference possible
    /// since notebooks are one-level only).
    pub fn can_move_to_notebook(
        _note_id: EntityId,
        _target_notebook_id: Option<EntityId>,
    ) -> bool {
        // Notebooks are flat (one level of stacks), so no cycles possible.
        true
    }
}

/// Business rule validation for tags.
pub mod tag {
    use super::*;

    /// Validate a tag name.
    pub fn validate_name(name: &str) -> DomainResult<()> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(DomainError::Invalid("tag name cannot be empty".into()));
        }
        if trimmed.len() > 50 {
            return Err(DomainError::Invalid("tag name too long (max 50 chars)".into()));
        }
        Ok(())
    }
}

/// Extract `[[wikilink]]` targets from note body text.
///
/// Returns distinct link targets in order of first appearance, trimmed. Empty
/// links (`[[]]`) are ignored.
pub fn extract_wikilinks(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut rest = body;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        if let Some(end) = after.find("]]") {
            let target = after[..end].trim();
            if !target.is_empty() && seen.insert(target.to_string()) {
                out.push(target.to_string());
            }
            rest = &after[end + 2..];
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod wikilink_tests {
    use super::extract_wikilinks;

    #[test]
    fn finds_links_in_order_deduped() {
        let body = "See [[Alpha]] and [[Beta]], then [[Alpha]] again. Not [[ ]].";
        assert_eq!(extract_wikilinks(body), vec!["Alpha", "Beta"]);
    }

    #[test]
    fn no_links_returns_empty() {
        assert!(extract_wikilinks("plain text").is_empty());
    }

    #[test]
    fn unterminated_link_ignored() {
        assert!(extract_wikilinks("[[unterminated").is_empty());
    }
}
