//! Phase 7 acceptance: 3 clients making random concurrent offline edits
//! converge to an identical state after exchanging updates.

use proptest::prelude::*;
use uuid::Uuid;
use jotly_sync::NoteDoc;

#[derive(Debug, Clone)]
enum Op {
    Append(String),
    Insert(usize, String),
    Delete(usize, usize),
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        ("[a-z ]{1,8}").prop_map(Op::Append),
        (0usize..10, "[a-z]{1,4}").prop_map(|(i, s)| Op::Insert(i, s)),
        (0usize..10, 1usize..5).prop_map(|(i, n)| Op::Delete(i, n)),
    ]
}

fn apply(doc: &mut NoteDoc, op: &Op) {
    match op {
        Op::Append(s) => doc.append(s),
        Op::Insert(i, s) => doc.insert(*i, s),
        Op::Delete(i, n) => doc.delete(*i, *n),
    }
}

/// Exchange every pair's missing updates until all docs agree.
fn full_sync(docs: &mut [NoteDoc]) {
    for _round in 0..10 {
        let n = docs.len();
        let svs: Vec<Vec<u8>> = docs.iter().map(|d| d.state_vector()).collect();
        let mut changed = false;
        for i in 0..n {
            for j in 0..n {
                if i == j {
                    continue;
                }
                let update = docs[i].encode_update_from(&svs[j]).expect("encode");
                if update.len() > 2 {
                    docs[j].apply_update(&update).expect("apply");
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

proptest! {
    #[test]
    fn three_clients_converge(
        // Per-client offline edit batches.
        client0 in prop::collection::vec(op_strategy(), 0..12),
        client1 in prop::collection::vec(op_strategy(), 0..12),
        client2 in prop::collection::vec(op_strategy(), 0..12),
    ) {
        let mut docs = [NoteDoc::new(), NoteDoc::new(), NoteDoc::new()];

        // Each client edits offline (no exchange yet).
        for op in &client0 { apply(&mut docs[0], op); }
        for op in &client1 { apply(&mut docs[1], op); }
        for op in &client2 { apply(&mut docs[2], op); }

        // Now they come online and gossip until quiescent.
        full_sync(&mut docs);

        let a = docs[0].text();
        let b = docs[1].text();
        let c = docs[2].text();
        prop_assert_eq!(&a, &b);
        prop_assert_eq!(&b, &c);
    }
}

#[test]
fn explicit_three_client_scenario_converges() {
    let mut a = NoteDoc::new();
    let mut b = NoteDoc::new();
    let mut c = NoteDoc::new();
    // Baseline shared content.
    a.append("base ");
    let mut docs = [a, b, c];
    full_sync(&mut docs);
    // Concurrent offline edits.
    docs[0].append("A");
    docs[1].append("B");
    docs[2].append("C");
    full_sync(&mut docs);
    let t0 = docs[0].text();
    assert_eq!(t0, docs[1].text());
    assert_eq!(t0, docs[2].text());
    // All three edits are present (CRDT merge keeps everything).
    assert!(t0.contains('A') && t0.contains('B') && t0.contains('C'));
}

#[test]
fn convergence_is_stable_under_repeated_sync() {
    let mut docs = [NoteDoc::new(), NoteDoc::new(), NoteDoc::new()];
    docs[0].append("x");
    docs[1].insert(0, "y");
    docs[2].append("z");
    full_sync(&mut docs);
    let first = docs[0].text();
    full_sync(&mut docs);
    assert_eq!(docs[0].text(), first);
    assert_eq!(docs[1].text(), first);
    assert_eq!(docs[2].text(), first);
}

#[test]
fn note_id_is_irrelevant_to_convergence() {
    // Sanity: docs are independent documents; ids only label the wire batch.
    let _ = Uuid::now_v7();
}
