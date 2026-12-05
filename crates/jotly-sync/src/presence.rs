//! Ephemeral presence (cursors) for real-time co-editing.
//!
//! Presence is not persisted: each client broadcasts its caret and identity,
//! and the server/peers drop entries that have not been refreshed recently.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use uuid::Uuid;

use jotly_core::Presence;

/// A presence registry keyed by (note, client).
#[derive(Default)]
pub struct PresenceStore {
    inner: Mutex<HashMap<(Uuid, u64), Entry>>,
}

struct Entry {
    presence: Presence,
    seen: Instant,
}

impl PresenceStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record/refresh a client's presence for a note.
    pub fn update(&self, mut p: Presence) {
        p.last_seen_ms = chrono::Utc::now().timestamp_millis() as u64;
        let mut map = self.inner.lock().unwrap();
        map.insert(
            (p.note_id, p.client_id),
            Entry {
                presence: p,
                seen: Instant::now(),
            },
        );
    }

    /// Remove a client's presence (e.g. on disconnect).
    pub fn remove(&self, note_id: Uuid, client_id: u64) -> Option<Presence> {
        self.inner
            .lock()
            .unwrap()
            .remove(&(note_id, client_id))
            .map(|e| e.presence)
    }

    /// Snapshot the active presences for a note, dropping stale entries.
    pub fn snapshot(&self, note_id: Uuid, ttl: Duration) -> Vec<Presence> {
        let mut map = self.inner.lock().unwrap();
        map.retain(|_, e| e.seen.elapsed() <= ttl);
        map.values()
            .filter(|e| e.presence.note_id == note_id)
            .map(|e| e.presence.clone())
            .collect()
    }
}

/// A debouncer that coalesces local edits before broadcasting (Yjs updates are
/// applied immediately locally; the network flush is debounced).
#[derive(Debug, Clone)]
pub struct Coalescer {
    pub window_ms: u64,
    last_flush: Option<Instant>,
}

impl Coalescer {
    pub fn new(window_ms: u64) -> Self {
        Self {
            window_ms,
            last_flush: None,
        }
    }

    /// Whether enough time has passed to flush.
    pub fn should_flush(&self) -> bool {
        match self.last_flush {
            None => true,
            Some(t) => t.elapsed().as_millis() as u64 >= self.window_ms,
        }
    }

    /// Mark a flush as having happened.
    pub fn mark_flushed(&mut self) {
        self.last_flush = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presence(note: Uuid, client: u64, cursor: u32) -> Presence {
        Presence {
            note_id: note,
            client_id: client,
            user_name: format!("user{client}"),
            color: "#6E8137".into(),
            cursor,
            last_seen_ms: 0,
        }
    }

    #[test]
    fn update_and_snapshot() {
        let store = PresenceStore::new();
        let note = Uuid::now_v7();
        store.update(presence(note, 1, 5));
        store.update(presence(note, 2, 9));
        let snap = store.snapshot(note, Duration::from_secs(30));
        assert_eq!(snap.len(), 2);
        // Other notes are isolated.
        let other = Uuid::now_v7();
        assert!(store.snapshot(other, Duration::from_secs(30)).is_empty());
    }

    #[test]
    fn stale_presence_is_dropped() {
        let store = PresenceStore::new();
        let note = Uuid::now_v7();
        store.update(presence(note, 1, 5));
        // A zero TTL drops everything.
        assert!(store.snapshot(note, Duration::from_millis(0)).is_empty());
    }

    #[test]
    fn remove_client() {
        let store = PresenceStore::new();
        let note = Uuid::now_v7();
        store.update(presence(note, 7, 1));
        assert!(store.remove(note, 7).is_some());
        assert!(store.snapshot(note, Duration::from_secs(30)).is_empty());
    }

    #[test]
    fn coalescer_window() {
        let mut c = Coalescer::new(200);
        assert!(c.should_flush());
        c.mark_flushed();
        assert!(!c.should_flush());
        std::thread::sleep(Duration::from_millis(210));
        assert!(c.should_flush());
    }
}
