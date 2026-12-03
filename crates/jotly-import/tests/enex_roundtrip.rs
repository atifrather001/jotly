//! Phase 5 acceptance: round-trip a 1,000-note `.enex` fixture preserving
//! titles, dates, and tags.

use std::collections::HashMap;
use uuid::Uuid;

use jotly_core::Note;
use jotly_export::export_notes_enex;
use jotly_import::import_enex;

fn make_note(i: usize, now: chrono::DateTime<chrono::Utc>) -> Note {
    Note {
        id: Uuid::now_v7(),
        notebook_id: None,
        title: format!("Note {}", i),
        body_ydoc: b"{}".to_vec(),
        body_text: format!("Body of note {} with checklist [ ] and table | a | b |", i),
        created: now - chrono::Duration::seconds(i as i64),
        updated: now - chrono::Duration::seconds(i as i64),
        pinned: false,
        encrypted: false,
        source_url: None,
        location: None,
        deleted_at: None,
    }
}

#[test]
fn enex_roundtrip_1000_notes_preserves_titles_dates_tags() {
    let dir = tempfile::tempdir().unwrap();
    let now = chrono::Utc::now();

    // Build 1,000 notes and per-note tags (cycled).
    let tag_names = ["work", "personal", "project", "archive"];
    let mut notes = Vec::with_capacity(1000);
    let mut tags_by_note: HashMap<Uuid, Vec<String>> = HashMap::new();
    for i in 0..1000 {
        let n = make_note(i, now);
        let mut ts = vec![tag_names[i % tag_names.len()].to_string()];
        if i % 3 == 0 {
            ts.push("even".to_string());
        }
        tags_by_note.insert(n.id, ts);
        notes.push(n);
    }

    let enex_path = dir.path().join("roundtrip.enex");
    export_notes_enex(&notes, &tags_by_note, &enex_path).unwrap();
    assert!(enex_path.exists());

    let xml = std::fs::read_to_string(&enex_path).unwrap();
    let imported = import_enex(&xml).unwrap();

    assert_eq!(imported.notes.len(), 1000, "note count must round-trip");

    // Titles preserved.
    for (i, n) in imported.notes.iter().enumerate() {
        assert_eq!(n.title, format!("Note {}", i), "title mismatch at {i}");
    }

    // Dates preserved (created <= original within 1s tolerance for serialization).
    for (i, n) in imported.notes.iter().enumerate() {
        let orig = &notes[i];
        let diff = (n.created - orig.created).num_seconds().abs();
        assert!(diff <= 1, "created date drifted for note {i}: {diff}s");
    }

    // Tags deduped and note/tag links preserved.
    let distinct_tags: std::collections::HashSet<_> = imported.tags.iter().map(|t| t.name.clone()).collect();
    assert_eq!(distinct_tags.len(), 5, "expected 5 distinct tags (4 + 'even')");
    assert_eq!(imported.note_tags.len(), 1000 + (1000 / 3 + 1), "note_tag edges mismatch");

    // Body text preserved (checklist/table markers survive as text).
    assert!(imported.notes[0].body_text.contains("checklist"));
    assert!(imported.notes[0].body_text.contains("table"));
}
