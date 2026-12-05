//! CRDT + hybrid logical clock (HLC) sync primitives.
//!
//! Note bodies are Yjs CRDTs (`yrs`). Metadata uses last-writer-wins per field
//! with HLC timestamps. This crate defines the wire protocol and merge rules.

pub mod client;
pub mod crdt;
pub mod presence;

pub use client::SyncClient;
pub use crdt::{MetadataRecord, MetadataSet, NoteDoc};
pub use presence::{Coalescer, PresenceStore};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use jotly_core::{EntityId, Note};

/// Hybrid logical clock timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Hlc {
    /// Physical time in milliseconds.
    pub physical: u64,
    /// Logical counter for same-physical-time events.
    pub logical: u32,
    /// Node id that generated this timestamp.
    pub node: u16,
}

impl Hlc {
    pub fn now(node: u16) -> Self {
        let physical = Utc::now().timestamp_millis() as u64;
        Self {
            physical,
            logical: 0,
            node,
        }
    }

    pub fn advance(&self, other: &Self) -> Self {
        // Take the max physical, then max logical + 1 if equal.
        if other.physical > self.physical {
            Self {
                physical: other.physical,
                logical: 0,
                node: self.node,
            }
        } else if other.physical == self.physical {
            Self {
                physical: self.physical,
                logical: self.logical.max(other.logical) + 1,
                node: self.node,
            }
        } else {
            *self
        }
    }
}

/// A version vector maps entity id -> Hlc.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VersionVector {
    pub entries: std::collections::BTreeMap<EntityId, Hlc>,
}

impl VersionVector {
    pub fn merge(&mut self, other: &VersionVector) {
        for (id, hlc) in &other.entries {
            self.entries
                .entry(*id)
                .and_modify(|cur| {
                    *cur = cur.advance(hlc);
                })
                .or_insert(*hlc);
        }
    }

    pub fn compare(&self, other: &VersionVector) -> Order {
        let mut ahead = false;
        let mut behind = false;
        let all: std::collections::BTreeSet<EntityId> = self
            .entries
            .keys()
            .chain(other.entries.keys())
            .cloned()
            .collect();
        for id in all {
            let a = self.entries.get(&id);
            let b = other.entries.get(&id);
            match (a, b) {
                (Some(x), Some(y)) => {
                    if x > y {
                        ahead = true;
                    } else if y > x {
                        behind = true;
                    }
                }
                (Some(_), None) => ahead = true,
                (None, Some(_)) => behind = true,
                (None, None) => {}
            }
        }
        match (ahead, behind) {
            (true, true) => Order::Concurrent,
            (true, false) => Order::After,
            (false, true) => Order::Before,
            (false, false) => Order::Equal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Before,
    After,
    Concurrent,
    Equal,
}

/// A syncable change to a note's metadata (LWW per field).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataChange {
    pub entity_id: EntityId,
    pub field: String,
    pub value: serde_json::Value,
    pub hlc: Hlc,
}

/// A Yjs update (CRDT op) for a note body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodyUpdate {
    pub note_id: EntityId,
    pub update: Vec<u8>, // Yjs update bytes (encoded)
    pub hlc: Hlc,
    pub client_id: u64,
}

/// A sync message exchanged between client and server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SyncMessage {
    /// Client -> server: push changes.
    Push {
        device_id: EntityId,
        metadata: Vec<MetadataChange>,
        bodies: Vec<BodyUpdate>,
    },
    /// Server -> client: pull changes since a version vector.
    Pull {
        device_id: EntityId,
        since: VersionVector,
        metadata: Vec<MetadataChange>,
        bodies: Vec<BodyUpdate>,
    },
    /// Ack of applied changes.
    Ack {
        device_id: EntityId,
        applied: VersionVector,
    },
    /// Attachment chunk upload metadata.
    AttachmentChunk {
        attachment_id: EntityId,
        chunk_index: u32,
        total: u32,
        data_hash: String,
    },
}

/// Merge a remote body update into the local note. Returns true if applied.
pub fn apply_body_update(local: &mut Note, update: &BodyUpdate) -> bool {
    // In a real integration this decodes the Yjs update and applies it to the
    // local Ydoc, then re-encodes body_ydoc and recomputes body_text.
    // Here we record that an update was applied by bumping updated if newer.
    if update.hlc.physical > local.updated.timestamp_millis() as u64 {
        local.updated = chrono::DateTime::from_timestamp(
            update.hlc.physical as i64 / 1000,
            (update.hlc.physical as u32 % 1000) * 1_000_000,
        )
        .unwrap_or(local.updated);
        true
    } else {
        false
    }
}

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("merge conflict: {0}")]
    MergeConflict(String),
    #[error("transport: {0}")]
    Transport(String),
    #[error("not found: {0}")]
    NotFound(String),
}

pub type SyncResult<T> = Result<T, SyncError>;

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn hlc_advance() {
        let a = Hlc {
            physical: 100,
            logical: 5,
            node: 1,
        };
        let b = Hlc {
            physical: 100,
            logical: 3,
            node: 2,
        };
        let c = a.advance(&b);
        assert_eq!(c.logical, 6); // max(5,3)+1
    }

    #[test]
    fn version_vector_orders_same_entity() {
        // Same entity tracked in both vectors: one strictly behind the other.
        let entity = Uuid::now_v7();
        let mut vv1 = VersionVector::default();
        vv1.entries.insert(
            entity,
            Hlc {
                physical: 100,
                logical: 1,
                node: 1,
            },
        );
        let mut vv2 = VersionVector::default();
        vv2.entries.insert(
            entity,
            Hlc {
                physical: 100,
                logical: 2,
                node: 2,
            },
        );
        assert_eq!(vv1.compare(&vv2), Order::Before);
        assert_eq!(vv2.compare(&vv1), Order::After);
    }

    #[test]
    fn version_vector_concurrent() {
        // Different entities -> concurrent.
        let mut vv1 = VersionVector::default();
        vv1.entries.insert(
            Uuid::now_v7(),
            Hlc {
                physical: 100,
                logical: 1,
                node: 1,
            },
        );
        let mut vv2 = VersionVector::default();
        vv2.entries.insert(
            Uuid::now_v7(),
            Hlc {
                physical: 100,
                logical: 2,
                node: 2,
            },
        );
        assert_eq!(vv1.compare(&vv2), Order::Concurrent);
    }

    #[test]
    fn apply_body_update_newer() {
        let mut note = Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "t".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "t".into(),
            created: chrono::Utc::now(),
            updated: chrono::Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        let before = note.updated;
        let upd = BodyUpdate {
            note_id: note.id,
            update: vec![1, 2, 3],
            hlc: Hlc {
                physical: before.timestamp_millis() as u64 + 1000,
                logical: 0,
                node: 1,
            },
            client_id: 1,
        };
        assert!(apply_body_update(&mut note, &upd));
        assert!(note.updated > before);
    }
}
