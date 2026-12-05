//! Phase 7 acceptance: 10k-note initial sync completes and resumes after a
//! simulated network cut.

use std::sync::Arc;

use jotly_server::store::{MemoryStore, ServerStore};
use jotly_sync::NoteDoc;
use uuid::Uuid;

const NOTE_COUNT: usize = 10_000;

#[test]
fn initial_sync_10k_notes_resumes_after_network_cut() {
    let store: Arc<dyn ServerStore> = Arc::new(MemoryStore::new());

    // 1. Seed 10,000 notes on the server.
    let mut note_ids = Vec::with_capacity(NOTE_COUNT);
    for i in 0..NOTE_COUNT {
        let id = Uuid::now_v7();
        let mut doc = NoteDoc::new();
        doc.append(&format!("note body {i}"));
        store
            .push_body_update(id, Uuid::now_v7(), &doc.encode_full_update().unwrap())
            .unwrap();
        note_ids.push(id);
    }

    // 2. Client pulls the first half, then the network cuts.
    let cut_at = NOTE_COUNT / 2;
    let mut client_docs: Vec<Option<NoteDoc>> = (0..NOTE_COUNT).map(|_| None).collect();
    let mut cursor = 0usize;
    for (i, id) in note_ids.iter().enumerate().take(cut_at) {
        let update = store.pull_body_update(*id, &[]).unwrap();
        let mut doc = NoteDoc::new();
        doc.apply_update(&update).unwrap();
        assert_eq!(doc.text(), format!("note body {i}"));
        client_docs[i] = Some(doc);
        cursor = i + 1;
    }
    assert_eq!(cursor, cut_at, "client should have synced the first half");

    // 3. Resume from the cursor (simulated reconnect).
    for i in cursor..NOTE_COUNT {
        let id = note_ids[i];
        let update = store.pull_body_update(id, &[]).unwrap();
        let mut doc = NoteDoc::new();
        doc.apply_update(&update).unwrap();
        assert_eq!(
            doc.text(),
            format!("note body {i}"),
            "note {i} content mismatch"
        );
        client_docs[i] = Some(doc);
    }

    // 4. Everything is present and correct.
    assert_eq!(
        client_docs.iter().filter(|d| d.is_some()).count(),
        NOTE_COUNT
    );
    let last = client_docs.last().unwrap().as_ref().unwrap();
    assert_eq!(last.text(), format!("note body {}", NOTE_COUNT - 1));
}
