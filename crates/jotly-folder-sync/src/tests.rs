//! Several simulated computers sharing one folder.

use super::*;
use jotly_store::{NoteRepo, NotebookRepo};

struct Pc {
    db: PathBuf,
    blobs: PathBuf,
    eng: Engine,
}

impl Pc {
    fn new(root: &Path, name: &str) -> Pc {
        let data = root.join(name);
        std::fs::create_dir_all(&data).unwrap();
        let db = data.join("jotly.db");
        jotly_store::open(&db).unwrap();
        let eng = Engine::open(
            &data,
            &db,
            &data.join("blobs-root"),
            &format!("dev-{name}"),
            name,
        )
        .unwrap();
        Pc {
            db,
            blobs: data.join("blobs-root"),
            eng,
        }
    }
    fn lib(&self) -> Connection {
        jotly_store::open(&self.db).unwrap()
    }
    fn notebook(&self, name: &str) -> Uuid {
        let now = chrono::Utc::now();
        let nb = jotly_core::Notebook {
            id: Uuid::now_v7(),
            name: name.into(),
            stack: None,
            parent_id: None,
            color: None,
            created: now,
            updated: now,
            deleted_at: None,
        };
        NotebookRepo::new(&self.lib()).insert(&nb).unwrap();
        nb.id
    }
    fn add(&self, nb: Uuid, title: &str, html: &str) -> Uuid {
        let now = chrono::Utc::now();
        let n = jotly_core::Note {
            id: Uuid::now_v7(),
            notebook_id: Some(nb),
            title: title.into(),
            body_ydoc: html.as_bytes().to_vec(),
            body_text: html_to_text(html),
            created: now,
            updated: now,
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        NoteRepo::new(&self.lib()).insert(&n).unwrap();
        n.id
    }
    fn edit(&self, id: Uuid, title: Option<&str>, html: Option<&str>) {
        let lib = self.lib();
        let repo = NoteRepo::new(&lib);
        let mut n = repo.get(id).unwrap().unwrap();
        if let Some(t) = title {
            n.title = t.into();
        }
        if let Some(h) = html {
            n.body_ydoc = h.as_bytes().to_vec();
            n.body_text = html_to_text(h);
        }
        n.updated = chrono::Utc::now();
        repo.update(&n).unwrap();
    }
    fn attach(&self, note: Uuid, name: &str, data: &[u8]) -> Uuid {
        let stored = jotly_store::BlobStore::new(&self.blobs)
            .unwrap()
            .put_bytes(data)
            .unwrap();
        let a = jotly_core::Attachment {
            id: Uuid::now_v7(),
            note_id: Some(note),
            hash: stored.hash,
            mime: "application/pdf".into(),
            size: stored.size,
            filename: name.into(),
            ocr_text: None,
            ocr_status: jotly_core::OcrStatus::Pending,
            created: chrono::Utc::now(),
        };
        jotly_store::AttachmentRepo::new(&self.lib())
            .insert(&a)
            .unwrap();
        a.id
    }
    fn files(&self, note: Uuid) -> Vec<(String, Vec<u8>)> {
        let store = jotly_store::BlobStore::new(&self.blobs).unwrap();
        jotly_store::AttachmentRepo::new(&self.lib())
            .list_for_note(note)
            .unwrap()
            .into_iter()
            .map(|a| {
                (
                    a.filename,
                    std::fs::read(store.path_for(&a.hash).unwrap()).unwrap(),
                )
            })
            .collect()
    }
    fn get(&self, id: Uuid) -> Option<jotly_core::Note> {
        NoteRepo::new(&self.lib()).get(id).unwrap()
    }
    fn html(&self, id: Uuid) -> String {
        String::from_utf8(self.get(id).unwrap().body_ydoc).unwrap()
    }
    fn count(&self, nb: Uuid) -> usize {
        NoteRepo::new(&self.lib())
            .list()
            .unwrap()
            .iter()
            .filter(|n| n.notebook_id == Some(nb))
            .count()
    }
    fn sync(&mut self) -> SyncReport {
        let r = self.eng.tick(true);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        r
    }
}

fn setup() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let cloud = tmp.path().join("OneDrive");
    std::fs::create_dir_all(&cloud).unwrap();
    (tmp, cloud)
}

/// Let every computer sync a few times (like the cloud service copying files around).
fn settle(pcs: &mut [&mut Pc]) {
    for _ in 0..3 {
        for pc in pcs.iter_mut() {
            pc.sync();
        }
    }
}

#[test]
fn share_and_open_on_second_computer() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("Work");
    let n1 = a.add(nb, "Plan", "<p>Ship it</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    assert_eq!(folder, cloud.join("Jotly").join("Work"));
    a.sync();
    assert!(folder
        .join("devices/dev-a/notes")
        .join(format!("{n1}.json"))
        .exists());

    let found = b.eng.discover(&[("OneDrive".into(), cloud.clone())]).found;
    assert_eq!(found.len(), 1);
    // Out of time before the deep walk (a slow cloud drive on macOS): the
    // notebook in <cloud>/Jotly is still found, and the search says it stopped.
    let out = std::sync::Mutex::new(crate::Discovery::default());
    crate::discover_into(
        &[("OneDrive".into(), cloud.clone())],
        &[],
        std::time::Instant::now(),
        &out,
    );
    let d = out.into_inner().unwrap();
    assert_eq!(d.found.len(), 1);
    assert!(d.incomplete);
    assert!(d.searched[0].error.is_none());
    assert_eq!(found[0].name, "Work");
    let (id, _) = b.eng.join(Path::new(&found[0].folder)).unwrap();
    assert_eq!(id, nb);
    let r = b.sync();
    assert_eq!(r.changed_notes, vec![n1.to_string()]);
    assert_eq!(b.get(n1).unwrap().title, "Plan");
    assert_eq!(b.html(n1), "<p>Ship it</p>");
    assert_eq!(b.get(n1).unwrap().body_text, "Ship it");

    // An edit on B shows up on A.
    b.edit(n1, Some("Plan v2"), Some("<p>Ship it on Friday</p>"));
    b.sync();
    let r = a.sync();
    assert_eq!(r.changed_notes, vec![n1.to_string()]);
    assert_eq!(a.get(n1).unwrap().title, "Plan v2");
    assert_eq!(a.html(n1), "<p>Ship it on Friday</p>");

    // Status lists both computers.
    let st = a.eng.status();
    assert_eq!(st.len(), 1);
    assert_eq!(st[0].devices.len(), 2);
}

#[test]
fn simultaneous_edits_merge_without_losing_text() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("Home");
    let n = a.add(nb, "Groceries", "<p>milk</p><p>bread</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    b.sync();

    // Both computers edit before either sees the other's change.
    a.edit(n, None, Some("<p>milk</p><p>eggs</p><p>bread</p>"));
    b.edit(
        n,
        Some("Groceries for Saturday"),
        Some("<p>milk</p><p>bread</p><p>apples</p>"),
    );
    a.sync();
    b.sync();
    settle(&mut [&mut a, &mut b]);

    let expect = "<p>milk</p><p>eggs</p><p>bread</p><p>apples</p>";
    assert_eq!(a.html(n), expect);
    assert_eq!(b.html(n), expect);
    assert_eq!(a.get(n).unwrap().title, "Groceries for Saturday");
    assert_eq!(b.get(n).unwrap().title, "Groceries for Saturday");
}

#[test]
fn same_spot_edits_keep_both_and_converge() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("N");
    let n = a.add(nb, "T", "<p>Meet at</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    b.sync();
    a.edit(n, Some("From A"), Some("<p>Meet at noon</p>"));
    b.edit(n, Some("From B"), Some("<p>Meet at 3pm</p>"));
    a.sync();
    b.sync();
    settle(&mut [&mut a, &mut b]);
    let (ha, hb) = (a.html(n), b.html(n));
    assert_eq!(ha, hb);
    assert!(ha.contains("noon") && ha.contains("3pm"), "{ha}");
    // Title: last writer wins, the same on both.
    assert_eq!(a.get(n).unwrap().title, b.get(n).unwrap().title);
}

#[test]
fn edit_while_remote_change_arrives_merges() {
    // B saves locally in the same pass that brings A's change in.
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("N");
    let n = a.add(nb, "T", "<p>one</p><p>two</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    b.sync();
    a.edit(n, None, Some("<p>one A</p><p>two</p>"));
    a.sync();
    b.edit(n, None, Some("<p>one</p><p>two B</p>"));
    b.sync();
    a.sync();
    assert_eq!(b.html(n), "<p>one A</p><p>two B</p>");
    assert_eq!(a.html(n), "<p>one A</p><p>two B</p>");
}

#[test]
fn quiet_when_nothing_changes() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("N");
    let n = a.add(nb, "T", "<p>x</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    settle(&mut [&mut a, &mut b]);
    let fa = folder.join("devices/dev-a/notes").join(format!("{n}.json"));
    let before = std::fs::metadata(&fa).unwrap().modified().unwrap();
    for _ in 0..3 {
        assert!(a.sync().is_empty());
        assert!(b.sync().is_empty());
    }
    assert_eq!(std::fs::metadata(&fa).unwrap().modified().unwrap(), before);
}

#[test]
fn trash_restore_and_purge_follow() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("N");
    let n = a.add(nb, "T", "<p>x</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    b.sync();

    NoteRepo::new(&a.lib()).soft_delete(n).unwrap();
    a.sync();
    b.sync();
    assert!(b.get(n).unwrap().deleted_at.is_some());

    NoteRepo::new(&b.lib()).restore(n).unwrap();
    b.sync();
    a.sync();
    assert!(a.get(n).unwrap().deleted_at.is_none());

    NoteRepo::new(&a.lib()).hard_delete(n).unwrap();
    a.sync();
    b.sync();
    assert!(b.get(n).is_none());
    settle(&mut [&mut a, &mut b]);
    assert!(a.get(n).is_none() && b.get(n).is_none());
}

#[test]
fn moving_a_note_out_puts_it_in_the_others_trash() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("Shared");
    let other = a.notebook("Private");
    let n = a.add(nb, "T", "<p>x</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    b.sync();
    a.edit(n, None, None);
    {
        let lib = a.lib();
        let repo = NoteRepo::new(&lib);
        let mut note = repo.get(n).unwrap().unwrap();
        note.notebook_id = Some(other);
        repo.update(&note).unwrap();
    }
    a.sync();
    b.sync();
    assert!(b.get(n).unwrap().deleted_at.is_some());
    // A keeps it, untouched, in the private notebook.
    settle(&mut [&mut a, &mut b]);
    let an = a.get(n).unwrap();
    assert_eq!(an.notebook_id, Some(other));
    assert!(an.deleted_at.is_none());
    // Moving it back brings it back for B.
    {
        let lib = a.lib();
        let repo = NoteRepo::new(&lib);
        let mut note = repo.get(n).unwrap().unwrap();
        note.notebook_id = Some(nb);
        note.title = "Back".into();
        repo.update(&note).unwrap();
    }
    a.sync();
    b.sync();
    let bn = b.get(n).unwrap();
    assert!(bn.deleted_at.is_none());
    assert_eq!(bn.title, "Back");
}

#[test]
fn tags_and_notebook_name_sync() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("Work");
    let n = a.add(nb, "T", "<p>x</p>");
    // B already has a tag "urgent" in another spelling.
    let now = chrono::Utc::now();
    let urgent_b = jotly_core::Tag {
        id: Uuid::now_v7(),
        name: "Urgent".into(),
        parent_id: None,
        color: None,
        created: now,
        updated: now,
        deleted_at: None,
    };
    jotly_store::TagRepo::new(&b.lib())
        .insert(&urgent_b)
        .unwrap();
    let t1 = jotly_core::Tag {
        id: Uuid::now_v7(),
        name: "urgent".into(),
        parent_id: None,
        color: None,
        created: now,
        updated: now,
        deleted_at: None,
    };
    jotly_store::TagRepo::new(&a.lib()).insert(&t1).unwrap();
    jotly_store::NoteTagRepo::new(&a.lib())
        .set_for_note(n, &[t1.id])
        .unwrap();
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    let r = b.sync();
    assert!(r.tags_changed);
    assert_eq!(
        jotly_store::NoteTagRepo::new(&b.lib())
            .tags_for_note(n)
            .unwrap(),
        vec![urgent_b.id]
    );
    // No ping-pong over the spelling.
    settle(&mut [&mut a, &mut b]);
    assert!(a.sync().is_empty() && b.sync().is_empty());

    // Rename on B reaches A.
    b.lib()
        .execute(
            "UPDATE notebooks SET name = 'Work (team)' WHERE id = ?1",
            params![nb.as_bytes()],
        )
        .unwrap();
    b.sync();
    let r = a.sync();
    assert!(r.notebooks_changed);
    let name: String = a
        .lib()
        .query_row(
            "SELECT name FROM notebooks WHERE id = ?1",
            params![nb.as_bytes()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(name, "Work (team)");
    settle(&mut [&mut a, &mut b]);
    assert!(a.sync().is_empty() && b.sync().is_empty());
}

#[test]
fn cloud_conflict_copies_are_merged_and_removed() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("N");
    let n = a.add(nb, "T", "<p>base</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    b.sync();
    let a_notes = folder.join("devices/dev-a/notes");
    let own = a_notes.join(format!("{n}.json"));
    // Pretend OneDrive kept an older server copy next to A's file after a hiccup,
    // with an edit that A never saw (made by B and copied in).
    b.edit(n, None, Some("<p>base and more</p>"));
    b.sync();
    let b_file = folder.join("devices/dev-b/notes").join(format!("{n}.json"));
    let conflict = a_notes.join(format!("{n}-OFFICE-PC.json"));
    std::fs::copy(&b_file, &conflict).unwrap();
    std::fs::remove_file(&b_file).unwrap(); // B's own file not (yet) downloaded on A
    let r = a.sync();
    assert_eq!(r.changed_notes, vec![n.to_string()]);
    assert_eq!(a.html(n), "<p>base and more</p>");
    assert!(!conflict.exists(), "conflict copy removed");
    let merged: NoteFile = serde_json::from_str(&std::fs::read_to_string(&own).unwrap()).unwrap();
    let d = load_doc(&unb64(&merged.body).unwrap()).unwrap();
    assert_eq!(doc_text(&d), "<p>base and more</p>");
    // Unreadable or partly downloaded files are skipped, then read later.
    std::fs::write(
        folder.join("devices/dev-b/notes/partial.json"),
        "{\"jotly\":1,",
    )
    .unwrap();
    a.sync();
}

#[test]
fn three_computers_create_and_edit_at_once() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let mut c = Pc::new(tmp.path(), "c");
    let nb = a.notebook("Team");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    c.eng.join(&folder).unwrap();
    b.sync();
    c.sync();
    let na = a.add(nb, "from a", "<p>a</p>");
    let nb_ = b.add(nb, "from b", "<p>b</p>");
    let nc = c.add(nb, "from c", "<p>c</p>");
    settle(&mut [&mut a, &mut b, &mut c]);
    for pc in [&a, &b, &c] {
        assert_eq!(pc.count(nb), 3);
    }
    a.edit(nc, None, Some("<p>c</p><p>A was here</p>"));
    b.edit(nc, None, Some("<p>B was here</p><p>c</p>"));
    c.edit(nc, Some("from c, edited"), None);
    settle(&mut [&mut a, &mut b, &mut c]);
    let want = "<p>B was here</p><p>c</p><p>A was here</p>";
    for pc in [&a, &b, &c] {
        assert_eq!(pc.html(nc), want);
        assert_eq!(pc.get(nc).unwrap().title, "from c, edited");
        assert!(pc.get(na).is_some() && pc.get(nb_).is_some());
    }
}

#[test]
fn deleting_the_notebook_locally_only_unlinks() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("N");
    let n = a.add(nb, "T", "<p>x</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    b.sync();
    NotebookRepo::new(&b.lib()).soft_delete(nb).unwrap();
    b.sync();
    assert!(b.eng.status().is_empty());
    a.sync();
    assert!(a.get(n).unwrap().deleted_at.is_none());
    // Re-opening the folder brings the notebook back.
    b.eng.join(&folder).unwrap();
    b.sync();
    assert_eq!(b.eng.status().len(), 1);
}

#[test]
fn restored_backup_does_not_duplicate_text() {
    // B already has the same notes (e.g. restored from A's backup) before joining.
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("N");
    let n = a.add(nb, "T", "<p>same text</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    std::fs::copy(&a.db, &b.db).unwrap();
    let _ = std::fs::remove_file(b.db.with_extension("db-wal"));
    b.eng.join(&folder).unwrap();
    settle(&mut [&mut a, &mut b]);
    assert_eq!(a.html(n), "<p>same text</p>");
    assert_eq!(b.html(n), "<p>same text</p>");
}

#[test]
fn merge3_is_used_for_saves_from_a_stale_editor() {
    // The desktop app merges an editor save whose starting point is older than the library.
    let base = "<p>Intro</p><p>Body</p>";
    let editor = "<p>Intro, edited here</p><p>Body</p>";
    let library = "<p>Intro</p><p>Body</p><p>Added on the other computer</p>";
    assert_eq!(
        merge3(base, editor, library),
        "<p>Intro, edited here</p><p>Body</p><p>Added on the other computer</p>"
    );
}

#[test]
fn restoring_an_old_backup_does_not_push_old_text() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("N");
    let n = a.add(nb, "T", "<p>v1</p>");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    b.sync();
    std::thread::sleep(std::time::Duration::from_millis(5));
    a.edit(n, None, Some("<p>v1, edited on A</p>"));
    a.sync();
    b.sync();
    let backup = tmp.path().join("a-backup.db");
    a.lib()
        .execute_batch(&format!("VACUUM INTO '{}'", backup.display()))
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.edit(n, None, Some("<p>v2 from B</p>"));
    b.sync();
    a.sync();
    assert_eq!(a.html(n), "<p>v2 from B</p>");
    // A restores the older library.
    a.lib()
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    std::fs::copy(&backup, &a.db).unwrap();
    a.eng.library_replaced();
    settle(&mut [&mut a, &mut b]);
    assert_eq!(a.html(n), "<p>v2 from B</p>");
    assert_eq!(b.html(n), "<p>v2 from B</p>");
}

#[test]
fn attachment_files_sync() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    let nb = a.notebook("N");
    let n = a.add(nb, "T", "<p>x</p>");
    a.attach(n, "contract.pdf", b"%PDF-1.7 contract");
    let folder = a.eng.link_new(nb, &cloud).unwrap();
    a.sync();
    b.eng.join(&folder).unwrap();
    b.sync();
    assert_eq!(
        b.files(n),
        vec![("contract.pdf".to_string(), b"%PDF-1.7 contract".to_vec())]
    );

    // Added on both computers at once: both files end up on both.
    a.attach(n, "from-a.pdf", b"AAA");
    b.attach(n, "from-b.pdf", b"BBB");
    settle(&mut [&mut a, &mut b]);
    for pc in [&a, &b] {
        let mut names: Vec<String> = pc.files(n).into_iter().map(|f| f.0).collect();
        names.sort();
        assert_eq!(names, vec!["contract.pdf", "from-a.pdf", "from-b.pdf"]);
    }
    assert!(a.sync().is_empty() && b.sync().is_empty());

    // A file whose upload hasn't finished is picked up once it is complete.
    let big = vec![7u8; 100_000];
    let hash = blake3::hash(&big).to_hex().to_string();
    a.attach(n, "big.bin", &big);
    a.sync();
    let shared = folder.join("files").join(&hash);
    std::fs::write(&shared, &big[..1000]).unwrap(); // partly downloaded on B
    b.sync();
    assert_eq!(b.files(n).len(), 3);
    std::fs::write(&shared, &big).unwrap();
    b.sync();
    assert_eq!(b.files(n).len(), 4);

    // Removing an attachment on one computer removes it on the other.
    let gone = jotly_store::AttachmentRepo::new(&b.lib())
        .list_for_note(n)
        .unwrap()
        .into_iter()
        .find(|x| x.filename == "from-a.pdf")
        .unwrap();
    b.lib()
        .execute(
            "DELETE FROM attachments WHERE id = ?1",
            params![gone.id.as_bytes()],
        )
        .unwrap();
    b.sync();
    a.sync();
    assert!(!a.files(n).iter().any(|f| f.0 == "from-a.pdf"));
}

#[test]
fn opening_accepts_pasted_paths_and_parent_folders() {
    let (tmp, cloud) = setup();
    let mut a = Pc::new(tmp.path(), "a");
    let mut b = Pc::new(tmp.path(), "b");
    // Notebook kept deeper in the cloud drive, in a folder with a space.
    let docs = cloud.join("My Documents");
    std::fs::create_dir_all(&docs).unwrap();
    let nb = a.notebook("Work");
    a.add(nb, "T", "<p>x</p>");
    // Pasted with quotes and a trailing slash, as macOS "Copy as Pathname" + Terminal produce.
    let folder = a
        .eng
        .link_new(nb, Path::new(&format!("'{}/'", docs.display())))
        .unwrap();
    assert_eq!(folder, docs.join("Jotly").join("Work"));
    a.sync();

    // Discovery finds it below the cloud root.
    let d = b.eng.discover(&[
        ("OneDrive".into(), cloud.clone()),
        ("Missing".into(), tmp.path().join("nope")),
    ]);
    assert_eq!(d.found.len(), 1);
    assert!(d.searched[0].error.is_none());
    assert!(d.searched[1]
        .error
        .as_deref()
        .unwrap()
        .contains("not found"));

    // Opening the cloud root (quoted) finds the one notebook inside.
    let (id, name) = b
        .eng
        .join(Path::new(&format!("'{}'", cloud.display())))
        .unwrap();
    assert_eq!((id, name.as_str()), (nb, "Work"));
    b.sync();
    assert_eq!(b.count(nb), 1);

    // An empty cloud folder says what to do first.
    let empty = tmp.path().join("Dropbox");
    std::fs::create_dir_all(&empty).unwrap();
    let mut c = Pc::new(tmp.path(), "c");
    let e = c.eng.join(&empty).unwrap_err();
    assert!(e.contains("sharing a notebook first"), "{e}");
}

#[test]
fn clean_path_handles_pasted_forms() {
    assert_eq!(
        clean_path("  '/Users/a/Library/CloudStorage/OneDrive-X' "),
        PathBuf::from("/Users/a/Library/CloudStorage/OneDrive-X")
    );
    assert_eq!(clean_path("\"/tmp/x/\""), PathBuf::from("/tmp/x"));
    assert_eq!(
        clean_path("file:///Users/a/My%20Drive/"),
        PathBuf::from("/Users/a/My Drive")
    );
    #[cfg(not(windows))]
    assert_eq!(
        clean_path("/Users/a/My\\ Drive"),
        PathBuf::from("/Users/a/My Drive")
    );
}
