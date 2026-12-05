//! Phase 6 acceptance: encrypted notes are unreadable in the DB file and
//! excluded from full-text search while encrypted.

use jotly_core::Note;
use jotly_store::{open, NoteRepo};
use uuid::Uuid;

const MARKER: &str = "TOP_SECRET_PLAINTEXT_MARKER_8675309";

#[test]
fn encrypted_note_is_unreadable_in_db_file_and_not_searchable() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("jotly.db");

    // 1. Insert a note with a plaintext secret.
    {
        let conn = open(&db_path).unwrap();
        let repo = NoteRepo::new(&conn);
        repo.insert(&Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "Secret".into(),
            body_ydoc: MARKER.as_bytes().to_vec(),
            body_text: MARKER.to_string(),
            created: chrono::Utc::now(),
            updated: chrono::Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        })
        .unwrap();
        // It is searchable while plaintext.
        assert!(!repo.search(MARKER, 10).unwrap().is_empty());
    }

    // 2. Encrypt the note: body_ydoc = JSON payload, body_text cleared.
    let key = jotly_crypto::derive_master_key("correct horse", &[7u8; 16]).unwrap();
    {
        let conn = open(&db_path).unwrap();
        let repo = NoteRepo::new(&conn);
        let mut note = repo
            .list()
            .unwrap()
            .into_iter()
            .find(|n| n.title == "Secret")
            .unwrap();
        let payload = jotly_crypto::encrypt_note(key.as_bytes(), MARKER).unwrap();
        let bytes = jotly_crypto::payload_to_bytes(&payload).unwrap();
        note.body_ydoc = bytes;
        note.body_text = String::new();
        note.encrypted = true;
        note.updated = chrono::Utc::now();
        repo.update(&note).unwrap();

        // 3. Excluded from search while encrypted.
        assert!(
            repo.search(MARKER, 10).unwrap().is_empty(),
            "encrypted body must not be searchable"
        );

        // 4. Rebuild the DB so old pages/WAL don't retain plaintext, then checkpoint.
        conn.execute_batch("VACUUM;").unwrap();
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
    }

    // 5. The DB file (and WAL) must not contain the plaintext marker.
    let db_bytes = std::fs::read(&db_path).unwrap();
    assert!(
        !contains(&db_bytes, MARKER.as_bytes()),
        "plaintext leaked into DB file"
    );
    let wal = db_path.with_extension("db-wal");
    if let Ok(wal_bytes) = std::fs::read(&wal) {
        assert!(
            !contains(&wal_bytes, MARKER.as_bytes()),
            "plaintext leaked into WAL"
        );
    }

    // 6. Decrypt restores the plaintext and re-indexes it.
    {
        let conn = open(&db_path).unwrap();
        let repo = NoteRepo::new(&conn);
        let mut note = repo
            .list()
            .unwrap()
            .into_iter()
            .find(|n| n.title == "Secret")
            .unwrap();
        let payload = jotly_crypto::payload_from_bytes(&note.body_ydoc).unwrap();
        let plaintext = jotly_crypto::decrypt_note(key.as_bytes(), &payload).unwrap();
        assert_eq!(plaintext, MARKER);
        note.body_text = plaintext.clone();
        note.body_ydoc = plaintext.as_bytes().to_vec();
        note.encrypted = false;
        repo.update(&note).unwrap();
        assert!(
            !repo.search(MARKER, 10).unwrap().is_empty(),
            "decrypted body must be searchable again"
        );
    }
}

#[test]
fn wrong_passphrase_fails_to_decrypt() {
    let key_a = jotly_crypto::derive_master_key("right", &[1u8; 16]).unwrap();
    let key_b = jotly_crypto::derive_master_key("wrong", &[2u8; 16]).unwrap();
    let payload = jotly_crypto::encrypt_note(key_a.as_bytes(), "secret body").unwrap();
    assert!(jotly_crypto::decrypt_note(key_b.as_bytes(), &payload).is_err());
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}
