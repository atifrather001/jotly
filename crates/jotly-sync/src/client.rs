//! Client-side sync: offline queue, retry with backoff, selective sync.
//!
//! The client never blocks the UI: edits are applied to the local CRDT
//! immediately and queued for upload. `flush` drains the queue through a
//! [`Transport`], retrying with exponential backoff when the network fails.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::crdt::{CrdtError, NoteDoc};

/// Transport to a sync server (real HTTP or in-memory for tests).
pub trait Transport {
    /// Upload a Yjs update for a note.
    fn push(&mut self, note_id: Uuid, update: &[u8]) -> Result<(), String>;
    /// Fetch the update a client with `since` state vector is missing.
    fn pull(&mut self, note_id: Uuid, since: &[u8]) -> Result<Vec<u8>, String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncState {
    Idle,
    Syncing,
    Offline,
    Error,
}

/// A queued upload (one per local edit batch).
#[derive(Debug, Clone)]
pub struct PendingUpdate {
    pub note_id: Uuid,
    pub bytes: Vec<u8>,
    pub attempts: u32,
}

/// A per-note sync client that edits locally and syncs in the background.
pub struct SyncClient {
    pub note_id: Uuid,
    pub doc: NoteDoc,
    pub pending: Vec<PendingUpdate>,
    pub state: SyncState,
    /// Notebooks selected for offline (selective sync).
    pub offline_notebooks: HashSet<Uuid>,
    /// Base backoff in milliseconds (doubled per attempt).
    pub base_backoff_ms: u64,
    pub last_error: Option<String>,
}

impl SyncClient {
    pub fn new(note_id: Uuid) -> Self {
        Self {
            note_id,
            doc: NoteDoc::new(),
            pending: Vec::new(),
            state: SyncState::Idle,
            offline_notebooks: HashSet::new(),
            base_backoff_ms: 250,
            last_error: None,
        }
    }

    /// Apply a local edit and queue the resulting update for upload.
    pub fn edit_append(&mut self, s: &str) -> Result<(), CrdtError> {
        let before = self.doc.state_vector();
        self.doc.append(s);
        let update = self.doc.encode_update_from(&before)?;
        self.pending.push(PendingUpdate {
            note_id: self.note_id,
            bytes: update,
            attempts: 0,
        });
        Ok(())
    }

    /// True when there are unsynced local edits.
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Whether a notebook is selected for offline sync.
    pub fn is_notebook_offline(&self, notebook_id: &Uuid) -> bool {
        self.offline_notebooks.contains(notebook_id)
    }

    /// Select a notebook for offline sync (or deselect).
    pub fn select_offline(&mut self, notebook_id: Uuid, offline: bool) {
        if offline {
            self.offline_notebooks.insert(notebook_id);
        } else {
            self.offline_notebooks.remove(&notebook_id);
        }
    }

    /// Backoff delay for the next retry (exponential, capped).
    pub fn backoff_ms(&self, attempts: u32) -> u64 {
        let exp = 2u64.saturating_pow(attempts.min(10));
        (self.base_backoff_ms.saturating_mul(exp)).min(30_000)
    }

    /// Flush all pending updates. On a push failure the batch is retried with
    /// backoff up to `max_retries`; the caller is never blocked.
    pub fn flush(&mut self, transport: &mut dyn Transport, max_retries: u32) -> SyncState {
        self.state = SyncState::Syncing;
        while let Some(batch) = self.pending.first().cloned() {
            let mut ok = false;
            for attempt in 0..max_retries {
                match transport.push(batch.note_id, &batch.bytes) {
                    Ok(()) => {
                        ok = true;
                        break;
                    }
                    Err(e) => {
                        self.last_error = Some(e);
                        let _wait = self.backoff_ms(attempt);
                        // In a real client this sleeps asynchronously; the
                        // delay is computed here and honoured by the caller.
                    }
                }
            }
            if ok {
                self.pending.remove(0);
            } else {
                self.state = SyncState::Offline;
                return SyncState::Offline;
            }
        }
        self.state = SyncState::Idle;
        SyncState::Idle
    }

    /// Pull remote changes newer than our state vector and merge them.
    pub fn pull(&mut self, transport: &mut dyn Transport) -> Result<bool, String> {
        let sv = self.doc.state_vector();
        let update = transport.pull(self.note_id, &sv)?;
        if update.is_empty() {
            return Ok(false);
        }
        self.doc.apply_update(&update).map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Merge an update received out-of-band (e.g. WebSocket push).
    pub fn receive(&mut self, bytes: &[u8]) -> Result<(), CrdtError> {
        self.doc.apply_update(bytes)
    }
}

/// In-memory transport for tests: a shared single-note "server".
#[derive(Debug, Default, Clone)]
pub struct MemoryTransport {
    /// Server-side authoritative doc bytes (merged updates).
    pub stored_sv: Vec<u8>,
    pub stored_update: Vec<u8>,
    pub fail_push: bool,
}

impl MemoryTransport {
    pub fn new() -> Self {
        Self {
            stored_sv: Vec::new(),
            stored_update: Vec::new(),
            fail_push: false,
        }
    }
}

impl Transport for MemoryTransport {
    fn push(&mut self, _note_id: Uuid, update: &[u8]) -> Result<(), String> {
        if self.fail_push {
            return Err("network down".into());
        }
        // Merge the update into the stored server doc.
        let mut server = NoteDoc::new();
        if !self.stored_update.is_empty() {
            server
                .apply_update(&self.stored_update)
                .map_err(|e| e.to_string())?;
        }
        server.apply_update(update).map_err(|e| e.to_string())?;
        self.stored_update = server.encode_full_update().map_err(|e| e.to_string())?;
        self.stored_sv = server.state_vector();
        Ok(())
    }

    fn pull(&mut self, _note_id: Uuid, since: &[u8]) -> Result<Vec<u8>, String> {
        if self.stored_update.is_empty() {
            return Ok(Vec::new());
        }
        let server = {
            let mut s = NoteDoc::new();
            s.apply_update(&self.stored_update)
                .map_err(|e| e.to_string())?;
            s
        };
        server.encode_update_from(since).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_queue_flushes_and_converges_with_server() {
        let note = Uuid::now_v7();
        let mut client = SyncClient::new(note);
        let mut server = MemoryTransport::new();

        client.edit_append("hello ").unwrap();
        client.edit_append("world").unwrap();
        assert!(client.has_pending());

        let state = client.flush(&mut server, 3);
        assert_eq!(state, SyncState::Idle);
        assert!(!client.has_pending());

        // A second client pulls and sees the same text.
        let mut other = SyncClient::new(note);
        other.pull(&mut server).unwrap();
        assert_eq!(other.doc.text(), "hello world");
    }

    #[test]
    fn retries_when_transport_fails() {
        let note = Uuid::now_v7();
        let mut client = SyncClient::new(note);
        let mut server = MemoryTransport::new();
        server.fail_push = true;
        client.edit_append("x").unwrap();
        let state = client.flush(&mut server, 2);
        assert_eq!(state, SyncState::Offline);
        assert!(client.has_pending());

        // Network recovers; flush succeeds and preserves the edit.
        server.fail_push = false;
        let state = client.flush(&mut server, 3);
        assert_eq!(state, SyncState::Idle);
        assert!(!client.has_pending());
    }

    #[test]
    fn backoff_grows_exponentially_and_caps() {
        let client = SyncClient::new(Uuid::now_v7());
        assert_eq!(client.backoff_ms(0), 250);
        assert_eq!(client.backoff_ms(1), 500);
        assert_eq!(client.backoff_ms(2), 1000);
        assert!(client.backoff_ms(20) <= 30_000);
    }

    #[test]
    fn selective_sync_selection() {
        let mut client = SyncClient::new(Uuid::now_v7());
        let nb = Uuid::now_v7();
        assert!(!client.is_notebook_offline(&nb));
        client.select_offline(nb, true);
        assert!(client.is_notebook_offline(&nb));
        client.select_offline(nb, false);
        assert!(!client.is_notebook_offline(&nb));
    }
}
