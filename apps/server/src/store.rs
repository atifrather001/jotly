//! Server-side store abstraction.
//!
//! `MemoryStore` is the hermetic implementation used in tests and for
//! single-user self-hosting without Postgres. `PgStore` (behind the `postgres`
//! feature) is the production store wired in `docker-compose`.

use std::collections::HashMap;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use jotly_sync::NoteDoc;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("storage: {0}")]
    Storage(String),
    #[error("unauthorized")]
    Unauthorized,
}

pub type StoreResult<T> = Result<T, StoreError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub password_hash: String,
    pub created: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub created: DateTime<Utc>,
}

/// A chunk of an attachment upload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentChunk {
    pub hash: String,
    pub index: u32,
    pub total: u32,
    pub bytes: Vec<u8>,
}

/// A web clip stored on the server (fallback path).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipRecord {
    pub note_id: Uuid,
    pub title: String,
    pub url: String,
    pub text: String,
    pub clipped_at: String,
}

/// The server's persistence contract. All methods are synchronous and guarded
/// by internal locks so the axum handlers can call them from async free
/// functions (the store itself is `Send + Sync`).
pub trait ServerStore: Send + Sync {
    fn create_user(&self, email: &str, password_hash: &str) -> StoreResult<User>;
    fn find_user(&self, email: &str) -> StoreResult<User>;
    fn add_device(&self, user_id: Uuid, name: &str) -> StoreResult<Device>;
    fn list_devices(&self, user_id: Uuid) -> StoreResult<Vec<Device>>;
    fn remove_device(&self, user_id: Uuid, device_id: Uuid) -> StoreResult<()>;

    /// Push a Yjs update for a note (server merges for non-E2EE notes).
    fn push_body_update(&self, note_id: Uuid, device_id: Uuid, update: &[u8]) -> StoreResult<()>;
    /// Pull the update a client with `since` state vector is missing.
    fn pull_body_update(&self, note_id: Uuid, since: &[u8]) -> StoreResult<Vec<u8>>;
    /// Full state vector of a note (for initial sync cursors).
    fn body_state_vector(&self, note_id: Uuid) -> StoreResult<Vec<u8>>;
    /// Plaintext body text of a note (empty for unknown/E2EE-only notes).
    fn note_text(&self, note_id: Uuid) -> StoreResult<String>;
    /// Store opaque ciphertext for an E2EE note (server never merges these).
    fn put_e2ee_note(&self, note_id: Uuid, ciphertext: &[u8]) -> StoreResult<()>;
    fn get_e2ee_note(&self, note_id: Uuid) -> StoreResult<Vec<u8>>;

    /// Store a resumable attachment chunk, deduping by content hash.
    fn put_attachment_chunk(&self, chunk: AttachmentChunk) -> StoreResult<()>;
    fn attachment(&self, hash: &str) -> StoreResult<Vec<u8>>;
    fn attachment_complete(&self, hash: &str) -> StoreResult<bool>;

    /// Selective sync: mark a notebook as kept offline for a user.
    fn set_selective(&self, user_id: Uuid, notebook_id: Uuid, offline: bool) -> StoreResult<()>;
    fn selective(&self, user_id: Uuid) -> StoreResult<Vec<(Uuid, bool)>>;

    // ── Sharing ──
    fn create_share(&self, share: jotly_core::Share) -> StoreResult<jotly_core::Share>;
    fn share_by_token(&self, token: &str) -> StoreResult<jotly_core::Share>;
    fn revoke_share(&self, id: Uuid) -> StoreResult<bool>;
    fn grant(&self, grant: jotly_core::ShareGrant) -> StoreResult<()>;
    fn grants_for(&self, grantee_id: Uuid) -> StoreResult<Vec<jotly_core::ShareGrant>>;

    // ── Comments ──
    fn add_comment(&self, comment: jotly_core::Comment) -> StoreResult<jotly_core::Comment>;
    fn list_comments(&self, note_id: Uuid) -> StoreResult<Vec<jotly_core::Comment>>;
    fn resolve_comment(&self, id: Uuid, resolved: bool) -> StoreResult<bool>;

    // ── Presence ──
    fn presence_update(&self, presence: jotly_core::Presence) -> StoreResult<()>;
    fn presence_snapshot(&self, note_id: Uuid) -> StoreResult<Vec<jotly_core::Presence>>;
    fn presence_remove(&self, note_id: Uuid, client_id: u64) -> StoreResult<()>;

    // ── Web clips (fallback when the desktop app is not running) ──
    fn store_clip(&self, clip: ClipRecord) -> StoreResult<()>;
    fn get_clip(&self, note_id: Uuid) -> StoreResult<ClipRecord>;
}

/// Hermetic in-memory store.
#[derive(Default)]
pub struct MemoryStore {
    users: Mutex<HashMap<String, User>>,
    devices: Mutex<HashMap<Uuid, Device>>,
    notes: Mutex<HashMap<Uuid, NoteDoc>>,
    e2ee: Mutex<HashMap<Uuid, Vec<u8>>>,
    chunks: Mutex<HashMap<String, HashMap<u32, Vec<u8>>>>,
    chunk_meta: Mutex<HashMap<String, u32>>,
    selective: Mutex<HashMap<Uuid, Vec<(Uuid, bool)>>>,
    shares: Mutex<HashMap<String, jotly_core::Share>>,
    grants: Mutex<Vec<jotly_core::ShareGrant>>,
    comments: Mutex<Vec<jotly_core::Comment>>,
    presence: Mutex<HashMap<(Uuid, u64), jotly_core::Presence>>,
    clips: Mutex<HashMap<Uuid, ClipRecord>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ServerStore for MemoryStore {
    fn create_user(&self, email: &str, password_hash: &str) -> StoreResult<User> {
        let mut users = self.users.lock().unwrap();
        if users.contains_key(email) {
            return Err(StoreError::Conflict("email already registered".into()));
        }
        let user = User {
            id: Uuid::now_v7(),
            email: email.to_string(),
            password_hash: password_hash.to_string(),
            created: Utc::now(),
        };
        users.insert(email.to_string(), user.clone());
        Ok(user)
    }

    fn find_user(&self, email: &str) -> StoreResult<User> {
        self.users
            .lock()
            .unwrap()
            .get(email)
            .cloned()
            .ok_or(StoreError::NotFound)
    }

    fn add_device(&self, user_id: Uuid, name: &str) -> StoreResult<Device> {
        let mut devices = self.devices.lock().unwrap();
        let d = Device {
            id: Uuid::now_v7(),
            user_id,
            name: name.to_string(),
            created: Utc::now(),
        };
        devices.insert(d.id, d.clone());
        Ok(d)
    }

    fn list_devices(&self, user_id: Uuid) -> StoreResult<Vec<Device>> {
        let devices = self.devices.lock().unwrap();
        Ok(devices
            .values()
            .filter(|d| d.user_id == user_id)
            .cloned()
            .collect())
    }

    fn remove_device(&self, user_id: Uuid, device_id: Uuid) -> StoreResult<()> {
        let mut devices = self.devices.lock().unwrap();
        match devices.get(&device_id) {
            Some(d) if d.user_id == user_id => {
                devices.remove(&device_id);
                Ok(())
            }
            _ => Err(StoreError::NotFound),
        }
    }

    fn push_body_update(&self, note_id: Uuid, _device_id: Uuid, update: &[u8]) -> StoreResult<()> {
        let mut notes = self.notes.lock().unwrap();
        let doc = notes.entry(note_id).or_default();
        doc.apply_update(update)
            .map_err(|e| StoreError::Storage(e.to_string()))
    }

    fn pull_body_update(&self, note_id: Uuid, since: &[u8]) -> StoreResult<Vec<u8>> {
        let notes = self.notes.lock().unwrap();
        match notes.get(&note_id) {
            Some(doc) => doc
                .encode_update_from(since)
                .map_err(|e| StoreError::Storage(e.to_string())),
            None => Ok(Vec::new()),
        }
    }

    fn body_state_vector(&self, note_id: Uuid) -> StoreResult<Vec<u8>> {
        let notes = self.notes.lock().unwrap();
        Ok(notes
            .get(&note_id)
            .map(|d| d.state_vector())
            .unwrap_or_default())
    }

    fn note_text(&self, note_id: Uuid) -> StoreResult<String> {
        let notes = self.notes.lock().unwrap();
        Ok(notes.get(&note_id).map(|d| d.text()).unwrap_or_default())
    }

    fn put_e2ee_note(&self, note_id: Uuid, ciphertext: &[u8]) -> StoreResult<()> {
        self.e2ee
            .lock()
            .unwrap()
            .insert(note_id, ciphertext.to_vec());
        Ok(())
    }

    fn get_e2ee_note(&self, note_id: Uuid) -> StoreResult<Vec<u8>> {
        self.e2ee
            .lock()
            .unwrap()
            .get(&note_id)
            .cloned()
            .ok_or(StoreError::NotFound)
    }

    fn put_attachment_chunk(&self, chunk: AttachmentChunk) -> StoreResult<()> {
        let mut chunks = self.chunks.lock().unwrap();
        let entry = chunks.entry(chunk.hash.clone()).or_default();
        entry.insert(chunk.index, chunk.bytes);
        self.chunk_meta
            .lock()
            .unwrap()
            .insert(chunk.hash, chunk.total);
        Ok(())
    }

    fn attachment(&self, hash: &str) -> StoreResult<Vec<u8>> {
        let chunks = self.chunks.lock().unwrap();
        let parts = chunks.get(hash).ok_or(StoreError::NotFound)?;
        let total = *self
            .chunk_meta
            .lock()
            .unwrap()
            .get(hash)
            .ok_or(StoreError::NotFound)?;
        let mut out = Vec::new();
        for i in 0..total {
            let part = parts.get(&i).ok_or(StoreError::NotFound)?;
            out.extend_from_slice(part);
        }
        Ok(out)
    }

    fn attachment_complete(&self, hash: &str) -> StoreResult<bool> {
        let chunks = self.chunks.lock().unwrap();
        let total = self
            .chunk_meta
            .lock()
            .unwrap()
            .get(hash)
            .copied()
            .unwrap_or(0);
        if total == 0 {
            return Ok(false);
        }
        Ok((0..total).all(|i| {
            chunks
                .get(hash)
                .map(|m| m.contains_key(&i))
                .unwrap_or(false)
        }))
    }

    fn set_selective(&self, user_id: Uuid, notebook_id: Uuid, offline: bool) -> StoreResult<()> {
        let mut map = self.selective.lock().unwrap();
        let entry = map.entry(user_id).or_default();
        entry.retain(|(nb, _)| *nb != notebook_id);
        entry.push((notebook_id, offline));
        Ok(())
    }

    fn selective(&self, user_id: Uuid) -> StoreResult<Vec<(Uuid, bool)>> {
        Ok(self
            .selective
            .lock()
            .unwrap()
            .get(&user_id)
            .cloned()
            .unwrap_or_default())
    }

    // ── Sharing ──

    fn create_share(&self, share: jotly_core::Share) -> StoreResult<jotly_core::Share> {
        self.shares
            .lock()
            .unwrap()
            .insert(share.token.clone(), share.clone());
        Ok(share)
    }

    fn share_by_token(&self, token: &str) -> StoreResult<jotly_core::Share> {
        self.shares
            .lock()
            .unwrap()
            .get(token)
            .cloned()
            .ok_or(StoreError::NotFound)
    }

    fn revoke_share(&self, id: Uuid) -> StoreResult<bool> {
        let mut shares = self.shares.lock().unwrap();
        for s in shares.values_mut() {
            if s.id == id && !s.revoked {
                s.revoked = true;
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn grant(&self, grant: jotly_core::ShareGrant) -> StoreResult<()> {
        self.grants.lock().unwrap().push(grant);
        Ok(())
    }

    fn grants_for(&self, grantee_id: Uuid) -> StoreResult<Vec<jotly_core::ShareGrant>> {
        Ok(self
            .grants
            .lock()
            .unwrap()
            .iter()
            .filter(|g| g.grantee_id == Some(grantee_id) && !g.revoked)
            .cloned()
            .collect())
    }

    // ── Comments ──

    fn add_comment(&self, comment: jotly_core::Comment) -> StoreResult<jotly_core::Comment> {
        self.comments.lock().unwrap().push(comment.clone());
        Ok(comment)
    }

    fn list_comments(&self, note_id: Uuid) -> StoreResult<Vec<jotly_core::Comment>> {
        Ok(self
            .comments
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.note_id == note_id)
            .cloned()
            .collect())
    }

    fn resolve_comment(&self, id: Uuid, resolved: bool) -> StoreResult<bool> {
        let mut comments = self.comments.lock().unwrap();
        for c in comments.iter_mut() {
            if c.id == id {
                c.resolved = resolved;
                c.updated = Utc::now();
                return Ok(true);
            }
        }
        Ok(false)
    }

    // ── Presence ──

    fn presence_update(&self, mut presence: jotly_core::Presence) -> StoreResult<()> {
        presence.last_seen_ms = Utc::now().timestamp_millis() as u64;
        self.presence
            .lock()
            .unwrap()
            .insert((presence.note_id, presence.client_id), presence);
        Ok(())
    }

    fn presence_snapshot(&self, note_id: Uuid) -> StoreResult<Vec<jotly_core::Presence>> {
        let now = Utc::now().timestamp_millis() as u64;
        let mut map = self.presence.lock().unwrap();
        // Drop entries older than 30s.
        map.retain(|_, p| now.saturating_sub(p.last_seen_ms) < 30_000);
        Ok(map
            .values()
            .filter(|p| p.note_id == note_id)
            .cloned()
            .collect())
    }

    fn presence_remove(&self, note_id: Uuid, client_id: u64) -> StoreResult<()> {
        self.presence.lock().unwrap().remove(&(note_id, client_id));
        Ok(())
    }

    fn store_clip(&self, clip: ClipRecord) -> StoreResult<()> {
        self.clips.lock().unwrap().insert(clip.note_id, clip);
        Ok(())
    }

    fn get_clip(&self, note_id: Uuid) -> StoreResult<ClipRecord> {
        self.clips
            .lock()
            .unwrap()
            .get(&note_id)
            .cloned()
            .ok_or(StoreError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_and_device_lifecycle() {
        let store = MemoryStore::new();
        let u = store.create_user("a@b.c", "hash").unwrap();
        assert!(store.create_user("a@b.c", "hash").is_err());
        let d = store.add_device(u.id, "MacBook").unwrap();
        assert_eq!(store.list_devices(u.id).unwrap().len(), 1);
        store.remove_device(u.id, d.id).unwrap();
        assert!(store.list_devices(u.id).unwrap().is_empty());
    }

    #[test]
    fn chunked_attachment_upload_and_dedupe() {
        let store = MemoryStore::new();
        let hash = "abc123";
        store
            .put_attachment_chunk(AttachmentChunk {
                hash: hash.into(),
                index: 0,
                total: 3,
                bytes: b"hello ".to_vec(),
            })
            .unwrap();
        assert!(!store.attachment_complete(hash).unwrap());
        store
            .put_attachment_chunk(AttachmentChunk {
                hash: hash.into(),
                index: 1,
                total: 3,
                bytes: b"world".to_vec(),
            })
            .unwrap();
        store
            .put_attachment_chunk(AttachmentChunk {
                hash: hash.into(),
                index: 2,
                total: 3,
                bytes: b"!".to_vec(),
            })
            .unwrap();
        assert!(store.attachment_complete(hash).unwrap());
        assert_eq!(store.attachment(hash).unwrap(), b"hello world!");

        // Re-uploading the same hash overwrites the same chunks (dedupe by hash).
        store
            .put_attachment_chunk(AttachmentChunk {
                hash: hash.into(),
                index: 0,
                total: 3,
                bytes: b"hello ".to_vec(),
            })
            .unwrap();
        assert_eq!(store.attachment(hash).unwrap(), b"hello world!");
    }

    #[test]
    fn body_updates_merge_and_pull_delta() {
        let store = MemoryStore::new();
        let note = Uuid::now_v7();
        let device = Uuid::now_v7();

        let mut doc = NoteDoc::new();
        // Capture what a peer knew *before* the edit.
        let sv_before = doc.state_vector();
        doc.append("server ");
        store
            .push_body_update(note, device, &doc.encode_full_update().unwrap())
            .unwrap();

        // A client that has nothing pulls everything.
        let full = store.pull_body_update(note, &[]).unwrap();
        let mut client = NoteDoc::new();
        client.apply_update(&full).unwrap();
        assert_eq!(client.text(), "server ");

        // A client with the pre-append SV pulls only the delta.
        let delta = store.pull_body_update(note, &sv_before).unwrap();
        let mut caught_up = NoteDoc::new();
        caught_up.apply_update(&delta).unwrap();
        assert_eq!(caught_up.text(), "server ");
    }

    #[test]
    fn e2ee_notes_stored_opaque() {
        let store = MemoryStore::new();
        let note = Uuid::now_v7();
        store.put_e2ee_note(note, b"ciphertext-blob").unwrap();
        assert_eq!(store.get_e2ee_note(note).unwrap(), b"ciphertext-blob");
    }
}
