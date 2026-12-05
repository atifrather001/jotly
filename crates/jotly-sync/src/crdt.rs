//! CRDT note document built on Yjs (`yrs`).
//!
//! A note body is a Yjs `Text` type. Updates are binary and can be merged in any
//! order, so clients that edit offline converge once they exchange updates.
//! This is the document unit that syncs between the desktop app and the server.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

#[derive(Debug, Error)]
pub enum CrdtError {
    #[error("encode error: {0}")]
    Encode(String),
    #[error("decode error: {0}")]
    Decode(String),
    #[error("apply error: {0}")]
    Apply(String),
}

/// A Yjs-backed note body.
pub struct NoteDoc {
    doc: Doc,
    text: yrs::TextRef,
}

impl std::fmt::Debug for NoteDoc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoteDoc")
            .field("len", &self.text_len())
            .finish()
    }
}

impl Default for NoteDoc {
    fn default() -> Self {
        Self::new()
    }
}

impl NoteDoc {
    pub fn new() -> Self {
        let doc = Doc::new();
        let text = doc.get_or_insert_text("content");
        Self { doc, text }
    }

    /// Current plaintext body.
    pub fn text(&self) -> String {
        let txn = self.doc.transact();
        self.text.get_string(&txn)
    }

    pub fn text_len(&self) -> usize {
        let txn = self.doc.transact();
        self.text.len(&txn) as usize
    }

    /// Append text at the end.
    pub fn append(&mut self, s: &str) {
        let mut txn = self.doc.transact_mut();
        let len = self.text.len(&txn);
        self.text.insert(&mut txn, len, s);
    }

    /// Insert text at a character offset (clamped to [0, len]).
    pub fn insert(&mut self, index: usize, s: &str) {
        let mut txn = self.doc.transact_mut();
        let len = self.text.len(&txn);
        let idx = (index as u32).min(len);
        self.text.insert(&mut txn, idx, s);
    }

    /// Delete `count` characters starting at `index`.
    pub fn delete(&mut self, index: usize, count: usize) {
        let mut txn = self.doc.transact_mut();
        let len = self.text.len(&txn);
        let idx = (index as u32).min(len);
        let cnt = (count as u32).min(len.saturating_sub(idx));
        if cnt > 0 {
            self.text.remove_range(&mut txn, idx, cnt);
        }
    }

    /// Current state vector (what this replica has seen).
    pub fn state_vector(&self) -> Vec<u8> {
        let txn = self.doc.transact();
        txn.state_vector().encode_v1()
    }

    /// Produce an update containing everything the peer with `peer_sv` is missing.
    /// An empty `peer_sv` is treated as "has nothing".
    pub fn encode_update_from(&self, peer_sv: &[u8]) -> Result<Vec<u8>, CrdtError> {
        let sv = if peer_sv.is_empty() {
            StateVector::default()
        } else {
            StateVector::decode_v1(peer_sv).map_err(|e| CrdtError::Decode(e.to_string()))?
        };
        let txn = self.doc.transact();
        Ok(txn.encode_state_as_update_v1(&sv))
    }

    /// Produce a full update (needs a fresh `StateVector::default()`).
    pub fn encode_full_update(&self) -> Result<Vec<u8>, CrdtError> {
        let txn = self.doc.transact();
        Ok(txn.encode_state_as_update_v1(&StateVector::default()))
    }

    /// Apply a binary update from a peer.
    pub fn apply_update(&mut self, bytes: &[u8]) -> Result<(), CrdtError> {
        let update = Update::decode_v1(bytes).map_err(|e| CrdtError::Decode(e.to_string()))?;
        let mut txn = self.doc.transact_mut();
        txn.apply_update(update)
            .map_err(|e| CrdtError::Apply(e.to_string()))?;
        Ok(())
    }

    /// Merge an update and return the resulting text.
    pub fn merge(&mut self, bytes: &[u8]) -> Result<String, CrdtError> {
        self.apply_update(bytes)?;
        Ok(self.text())
    }
}

/// A metadata change resolved by hybrid-logical-clock last-writer-wins.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MetadataRecord {
    pub field: String,
    pub value: serde_json::Value,
    pub hlc_physical: u64,
    pub hlc_logical: u32,
    pub hlc_node: u16,
}

impl MetadataRecord {
    pub fn newer_than(&self, other: &MetadataRecord) -> bool {
        (self.hlc_physical, self.hlc_logical, self.hlc_node)
            >= (other.hlc_physical, other.hlc_logical, other.hlc_node)
    }
}

/// Last-writer-wins metadata map keyed by field.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MetadataSet {
    pub fields: std::collections::BTreeMap<String, MetadataRecord>,
}

impl MetadataSet {
    pub fn apply(&mut self, rec: MetadataRecord) {
        match self.fields.get(&rec.field) {
            Some(cur) if !rec.newer_than(cur) => {}
            _ => {
                self.fields.insert(rec.field.clone(), rec);
            }
        }
    }

    pub fn merge(&mut self, other: &MetadataSet) {
        for rec in other.fields.values() {
            self.apply(rec.clone());
        }
    }

    pub fn get(&self, field: &str) -> Option<&serde_json::Value> {
        self.fields.get(field).map(|r| &r.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_and_delete() {
        let mut d = NoteDoc::new();
        d.append("hello world");
        assert_eq!(d.text(), "hello world");
        d.delete(5, 6);
        assert_eq!(d.text(), "hello");
        d.insert(5, " there");
        assert_eq!(d.text(), "hello there");
    }

    #[test]
    fn two_replicas_converge_after_exchange() {
        let mut a = NoteDoc::new();
        let mut b = NoteDoc::new();
        // Both start from the same empty doc.
        a.append("alpha");
        b.append("beta");
        // Exchange both ways.
        let ua = a.encode_full_update().unwrap();
        let ub = b.encode_full_update().unwrap();
        a.apply_update(&ub).unwrap();
        b.apply_update(&ua).unwrap();
        assert_eq!(a.text(), b.text());
    }

    #[test]
    fn delta_sync_uses_state_vector() {
        let mut a = NoteDoc::new();
        a.append("shared");
        let mut b = NoteDoc::new();
        b.apply_update(&a.encode_full_update().unwrap()).unwrap();
        // B already has everything; a delta from B's SV should be empty-ish and
        // applying it must not duplicate content.
        let before = b.text();
        let delta = a.encode_update_from(&b.state_vector()).unwrap();
        b.apply_update(&delta).unwrap();
        assert_eq!(b.text(), before);
    }

    #[test]
    fn metadata_lww() {
        let mut set = MetadataSet::default();
        set.apply(MetadataRecord {
            field: "title".into(),
            value: serde_json::json!("old"),
            hlc_physical: 1,
            hlc_logical: 0,
            hlc_node: 1,
        });
        set.apply(MetadataRecord {
            field: "title".into(),
            value: serde_json::json!("new"),
            hlc_physical: 2,
            hlc_logical: 0,
            hlc_node: 2,
        });
        assert_eq!(set.get("title").unwrap(), &serde_json::json!("new"));
        // Older write does not win.
        set.apply(MetadataRecord {
            field: "title".into(),
            value: serde_json::json!("older"),
            hlc_physical: 1,
            hlc_logical: 5,
            hlc_node: 3,
        });
        assert_eq!(set.get("title").unwrap(), &serde_json::json!("new"));
    }
}
