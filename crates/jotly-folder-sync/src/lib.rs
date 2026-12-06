//! Live notebook sync through a folder that a cloud service syncs
//! (OneDrive, iCloud Drive, Google Drive, Dropbox, or any shared folder).
//!
//! A shared notebook is a folder such as `OneDrive/Jotly/Work`:
//!
//! ```text
//! Work/
//!   jotly-notebook.json                 notebook id and name (written once)
//!   README.txt
//!   devices/<device-id>/device.json     computer name, last seen, notebook name
//!   devices/<device-id>/notes/<note-id>.json   this computer's copy of each note
//! ```
//!
//! Every computer writes only inside its own `devices/<id>/` folder, so two
//! computers never write the same file and cloud services have nothing to
//! fight over. Each computer reads the other computers' files and merges them:
//!
//! * the note body is a Yjs text document (CRDT): edits made at the same time
//!   on different computers merge, in any order, to the same result;
//! * title, pin, tags, trash and encrypted state are last-writer-wins fields
//!   with a hybrid logical clock;
//! * conflict copies that a cloud service makes anyway (`note (1).json`,
//!   `note-PCNAME.json`, `note (conflicted copy ...).json`) are merged like
//!   any other file and then removed from this computer's folder.
//!
//! The local SQLite library stays the app's working store. [`Engine::tick`]
//! moves local edits into the folder and folder changes into the library; the
//! desktop app runs it every couple of seconds and right after each save.

pub mod text;

use base64::Engine as _;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, OffsetKind, Options, ReadTxn, StateVector, Text, Transact, Update};

pub use text::merge3;

/// File that marks a folder as a Jotly shared notebook.
pub const MARKER: &str = "jotly-notebook.json";
/// Folder created inside a cloud folder to hold shared notebooks.
pub const APP_DIR: &str = "Jotly";
const FORMAT: u32 = 1;
const STATE_DB: &str = "folder-sync.db";
const HEARTBEAT_SECS: i64 = 60;

type Result<T> = std::result::Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ── File formats ──────────────────────────────────────────────────────────

/// Contents of `jotly-notebook.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotebookMarker {
    pub jotly: u32,
    pub notebook_id: Uuid,
    pub name: String,
    pub created: String,
    #[serde(default)]
    pub created_by: String,
}

/// A last-writer-wins value. `t` is a hybrid logical clock stamp that sorts
/// as a string: 16-digit milliseconds, `@`, device id.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Lww<T> {
    pub v: T,
    pub t: String,
}

impl<T: Clone + PartialEq> Lww<T> {
    fn merge(&mut self, other: &Lww<T>) -> bool {
        if other.t > self.t {
            *self = other.clone();
            return true;
        }
        false
    }
}

/// Note fields other than the body.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Fields {
    pub title: Lww<String>,
    pub pinned: Lww<bool>,
    /// None (live), "trash" (in the trash, or moved out of the notebook) or "purged".
    pub deleted: Lww<Option<String>>,
    /// Tag names.
    pub tags: Lww<Vec<String>>,
    /// Encrypted body (base64 ciphertext) while the note is encrypted.
    pub cipher: Lww<Option<String>>,
    /// Clock stamp of the latest body edit (the body itself merges as a CRDT).
    #[serde(default)]
    pub edited: String,
    /// Files in the Attachments panel, by attachment id. Merged as a union;
    /// a removal is a tombstone that wins.
    #[serde(default)]
    pub attachments: BTreeMap<String, AttRec>,
}

/// An attachment as shared through the folder. The file itself is in
/// `files/<hash>` (content-addressed, so it never conflicts).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AttRec {
    pub hash: String,
    pub mime: String,
    pub size: u64,
    pub filename: String,
    pub created: String,
    #[serde(default)]
    pub deleted: bool,
}

impl Fields {
    fn merge(&mut self, o: &Fields) -> bool {
        let a = self.title.merge(&o.title);
        let b = self.pinned.merge(&o.pinned);
        let c = self.deleted.merge(&o.deleted);
        let d = self.tags.merge(&o.tags);
        let e = self.cipher.merge(&o.cipher);
        let f = o.edited > self.edited;
        if f {
            self.edited = o.edited.clone();
        }
        let mut g = false;
        for (id, rec) in &o.attachments {
            match self.attachments.get_mut(id) {
                None => {
                    self.attachments.insert(id.clone(), rec.clone());
                    g = true;
                }
                Some(mine) if rec.deleted && !mine.deleted => {
                    mine.deleted = true;
                    g = true;
                }
                _ => {}
            }
        }
        a || b || c || d || e || f || g
    }
    fn max_t(&self) -> &str {
        [
            &self.title.t,
            &self.pinned.t,
            &self.deleted.t,
            &self.tags.t,
            &self.cipher.t,
            &self.edited,
        ]
        .into_iter()
        .max()
        .map(|s| s.as_str())
        .unwrap_or("")
    }
}

/// Contents of `devices/<id>/notes/<note-id>.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteFile {
    pub jotly: u32,
    pub note: Uuid,
    pub notebook: Uuid,
    pub created: String,
    pub device: String,
    pub fields: Fields,
    /// Base64 Yjs update holding the whole body document (HTML text).
    pub body: String,
}

/// Contents of `devices/<id>/device.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceFile {
    pub jotly: u32,
    pub device_id: String,
    pub name: String,
    #[serde(default)]
    pub platform: String,
    pub last_seen: String,
    pub notebook_name: Lww<String>,
}

// ── Status types ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct DeviceSeen {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub last_seen: String,
    pub this_device: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkStatus {
    pub notebook_id: String,
    pub notebook_name: String,
    pub folder: String,
    pub linked_at: String,
    pub last_sync: Option<String>,
    pub last_error: Option<String>,
    pub notes: usize,
    pub devices: Vec<DeviceSeen>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FoundNotebook {
    pub folder: String,
    pub notebook_id: String,
    pub name: String,
    pub devices: Vec<String>,
    pub linked: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchedFolder {
    pub name: String,
    pub path: String,
    /// Why the folder couldn't be read, if it couldn't.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Discovery {
    pub found: Vec<FoundNotebook>,
    pub searched: Vec<SearchedFolder>,
    /// The search stopped before it had looked everywhere (it ran out of
    /// time, usually because a cloud service was slow to list a folder).
    pub incomplete: bool,
}

/// Set on a searched folder until reading it finishes, so a search that gives
/// up while the cloud service is still listing that folder says so.
pub const STILL_READING: &str = "Still waiting for the cloud service to list this folder. On a Mac, OneDrive and Google Drive can take a while the first time. Wait a minute and click Look again, or type the notebook's folder (for example ~/Library/CloudStorage/OneDrive-Personal/Jotly/<notebook name>).";

/// Clean up a path typed or pasted by a person: surrounding quotes (macOS
/// "Copy as Pathname" and Terminal add them), `\ ` escapes, `file://` URLs,
/// `~` for the home folder, and a trailing slash.
pub fn clean_path(input: &str) -> PathBuf {
    let mut s = input.trim().to_string();
    for q in ['\'', '"'] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            s = s[1..s.len() - 1].to_string();
        }
    }
    s = s
        .trim_start_matches(['\'', '"'])
        .trim_end_matches(['\'', '"'])
        .to_string();
    if let Some(rest) = s.strip_prefix("file://") {
        s = percent_decode(rest);
    }
    if !cfg!(windows) {
        s = s.replace("\\ ", " ");
    }
    if s == "~" || s.starts_with("~/") || s.starts_with("~\\") {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            s = format!("{}{}", PathBuf::from(home).display(), &s[1..]);
        }
    }
    while s.len() > 1 && (s.ends_with('/') || (s.ends_with('\\') && !s.ends_with(":\\"))) {
        s.pop();
    }
    PathBuf::from(s)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A readable reason for a folder that can't be opened.
fn explain_io(path: &Path, e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => format!("Folder not found: {}", path.display()),
        std::io::ErrorKind::PermissionDenied => {
            if cfg!(target_os = "macos") {
                format!(
                    "Jotly isn't allowed to read {}. Open System Settings > Privacy & Security > Files and Folders (or Full Disk Access) and allow Jotly, then try again.",
                    path.display()
                )
            } else {
                format!("Jotly isn't allowed to read {}.", path.display())
            }
        }
        _ => format!("Can't read {}: {e}", path.display()),
    }
}

/// Shared notebook folders at or below `root`, at most `depth` levels down.
/// Hidden folders and notebook internals are skipped; the walk is capped so a
/// huge cloud drive stays quick.
///
/// Stops at `deadline`: on macOS, OneDrive and Google Drive (File Provider)
/// may fetch each folder's listing from the network the first time it is
/// read, so walking a large drive can take many minutes. The second value is
/// false when the walk stopped early.
fn find_notebooks(
    root: &Path,
    depth: usize,
    deadline: Option<std::time::Instant>,
) -> (Vec<PathBuf>, bool) {
    let mut out = Vec::new();
    let mut queue = vec![(root.to_path_buf(), 0usize)];
    let mut visited = 0usize;
    let mut complete = true;
    while let Some((dir, d)) = queue.pop() {
        visited += 1;
        if visited > 4000 || deadline.is_some_and(|t| std::time::Instant::now() >= t) {
            complete = false;
            break;
        }
        if dir.join(MARKER).exists() {
            out.push(dir);
            continue; // don't look inside a notebook
        }
        // iCloud Drive keeps not-yet-downloaded files as ".name.icloud".
        let placeholder = dir.join(format!(".{MARKER}.icloud"));
        if placeholder.exists() {
            request_download(&placeholder);
        }
        if d >= depth {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut subdirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .filter(|p| {
                let n = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                !n.starts_with('.') && n != "node_modules" && n != "devices" && n != "files"
            })
            .collect();
        // Look in "Jotly" folders first.
        subdirs.sort_by_key(|p| p.file_name().map(|n| n != APP_DIR).unwrap_or(true));
        for p in subdirs.into_iter().rev() {
            queue.push((p, d + 1));
        }
    }
    out.sort();
    (out, complete)
}

/// Notebook folders directly in `<root>/Jotly/`, where sharing puts them.
/// Cheap (two folder listings), so it runs before the deeper walk.
fn quick_notebooks(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if root.join(MARKER).exists() {
        out.push(root.to_path_buf());
        return out;
    }
    for base in [root.join(APP_DIR), root.to_path_buf()] {
        if base.join(MARKER).exists() {
            out.push(base.clone());
            continue;
        }
        if let Ok(rd) = std::fs::read_dir(&base) {
            for e in rd.flatten() {
                let p = e.path();
                if p.join(MARKER).exists() {
                    out.push(p);
                }
            }
        }
    }
    out
}

fn found_notebook(dir: &Path, linked: &[Uuid]) -> Option<FoundNotebook> {
    let m = read_marker(dir)?;
    let devices = std::fs::read_dir(dir.join("devices"))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let s = std::fs::read_to_string(e.path().join("device.json")).ok()?;
                    serde_json::from_str::<DeviceFile>(&s).ok().map(|d| d.name)
                })
                .collect()
        })
        .unwrap_or_default();
    Some(FoundNotebook {
        folder: dir.display().to_string(),
        notebook_id: m.notebook_id.to_string(),
        name: m.name,
        devices,
        linked: linked.contains(&m.notebook_id),
    })
}

/// Shared notebooks in the given cloud folders, searched a few levels deep
/// (`OneDrive/Jotly/Work`, but also `OneDrive/Documents/Jotly/Work`).
/// `roots` are (label, path). Each root is reported, with the reason when it
/// can't be read (on macOS, for example, file access not allowed).
///
/// Results go into `out` as they are found, so a caller that stops waiting
/// (a single folder listing can block for a long time on macOS) still has
/// what was found so far. First every root's `Jotly` folder is checked, then
/// the roots are walked deeper until `deadline`.
pub fn discover_into(
    roots: &[(String, PathBuf)],
    linked: &[Uuid],
    deadline: std::time::Instant,
    out: &std::sync::Mutex<Discovery>,
) {
    let lock = || out.lock().unwrap_or_else(|p| p.into_inner());
    let add = |dir: &Path| {
        if lock()
            .found
            .iter()
            .any(|f| f.folder == dir.display().to_string())
        {
            return;
        }
        if let Some(f) = found_notebook(dir, linked) {
            let mut d = lock();
            if !d.found.iter().any(|x| x.folder == f.folder) {
                d.found.push(f);
            }
        }
    };
    let mut readable = Vec::new();
    for (i, (label, root)) in roots.iter().enumerate() {
        lock().searched.push(SearchedFolder {
            name: label.clone(),
            path: root.display().to_string(),
            error: Some(STILL_READING.into()),
        });
        let error = match std::fs::read_dir(root) {
            Ok(_) => None,
            Err(e) => Some(explain_io(root, &e)),
        };
        if error.is_none() {
            for dir in quick_notebooks(root) {
                add(&dir);
            }
            readable.push(root);
        }
        lock().searched[i].error = error;
    }
    for root in readable {
        let (dirs, complete) = find_notebooks(root, 3, Some(deadline));
        for dir in dirs {
            add(&dir);
        }
        if !complete {
            lock().incomplete = true;
            break;
        }
    }
}

/// What a tick changed in the local library.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncReport {
    pub changed_notes: Vec<String>,
    pub notebooks_changed: bool,
    pub tags_changed: bool,
    pub errors: Vec<String>,
}

impl SyncReport {
    pub fn is_empty(&self) -> bool {
        self.changed_notes.is_empty() && !self.notebooks_changed && !self.tags_changed
    }
}

// ── Internal state ────────────────────────────────────────────────────────

/// Note values as they are in the local library, at the last sync.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
struct DbSnap {
    title: String,
    /// Plain (unencrypted) HTML body; None while encrypted.
    body: Option<String>,
    cipher: Option<String>,
    pinned: bool,
    trashed: bool,
    tags: Vec<String>,
    /// Attachment ids in the library, sorted.
    #[serde(default)]
    attachments: Vec<String>,
}

impl DbSnap {
    /// Same values apart from attachments.
    fn same_note(&self, o: &DbSnap) -> bool {
        self.title == o.title
            && self.body == o.body
            && self.cipher == o.cipher
            && self.pinned == o.pinned
            && self.trashed == o.trashed
            && self.tags == o.tags
    }
}

#[derive(Debug, Clone)]
struct NoteState {
    notebook: Uuid,
    created: String,
    doc: Vec<u8>,
    text: String,
    fields: Fields,
    db: Option<DbSnap>,
    /// No longer in this notebook on this computer (moved out or purged).
    detached: bool,
    dirty: bool,
    written: Option<String>,
    /// Needs saving to the state database.
    changed: bool,
}

#[derive(Debug, Clone)]
struct Link {
    notebook_id: Uuid,
    folder: PathBuf,
    linked_at: String,
    name: Lww<String>,
    db_name: Option<String>,
    last_sync: Option<String>,
    last_error: Option<String>,
    last_heartbeat: Option<chrono::DateTime<chrono::Utc>>,
    devices: Vec<DeviceSeen>,
    loaded: bool,
    device_dirty: bool,
}

/// Body document helpers (Yjs text holding the note's HTML).
fn new_doc() -> Doc {
    Doc::with_options(Options {
        offset_kind: OffsetKind::Bytes,
        ..Options::default()
    })
}

fn load_doc(bytes: &[u8]) -> Result<Doc> {
    let doc = new_doc();
    if !bytes.is_empty() {
        let u = Update::decode_v1(bytes).map_err(err)?;
        doc.transact_mut().apply_update(u).map_err(err)?;
    }
    Ok(doc)
}

fn doc_text(doc: &Doc) -> String {
    let t = doc.get_or_insert_text("html");
    let txn = doc.transact();
    t.get_string(&txn)
}

fn doc_bytes(doc: &Doc) -> Vec<u8> {
    doc.transact()
        .encode_state_as_update_v1(&StateVector::default())
}

/// Change the document's text from `old` (its current text) to `new`.
fn doc_set(doc: &Doc, old: &str, new: &str) {
    let edits = text::edits(old, new);
    if edits.is_empty() {
        return;
    }
    let t = doc.get_or_insert_text("html");
    let mut txn = doc.transact_mut();
    for e in edits.iter().rev() {
        if e.del > 0 {
            t.remove_range(&mut txn, e.at as u32, e.del as u32);
        }
        if !e.ins.is_empty() {
            t.insert(&mut txn, e.at as u32, &e.ins);
        }
    }
}

impl NoteState {
    fn set_text(&mut self, new: &str) -> Result<()> {
        if new == self.text {
            return Ok(());
        }
        let doc = load_doc(&self.doc)?;
        doc_set(&doc, &self.text, new);
        self.text = doc_text(&doc);
        self.doc = doc_bytes(&doc);
        Ok(())
    }
    fn merge_body(&mut self, bytes: &[u8]) -> Result<bool> {
        let doc = load_doc(&self.doc)?;
        let u = Update::decode_v1(bytes).map_err(err)?;
        doc.transact_mut().apply_update(u).map_err(err)?;
        let text = doc_text(&doc);
        let changed = text != self.text;
        self.text = text;
        self.doc = doc_bytes(&doc);
        Ok(changed)
    }
}

/// Values the local library should hold for a note, from the merged state.
fn desired(st: &NoteState) -> DbSnap {
    let tags = lower(&sorted_names(st.fields.tags.v.clone()));
    DbSnap {
        title: st.fields.title.v.clone(),
        body: if st.fields.cipher.v.is_some() {
            None
        } else {
            Some(st.text.clone())
        },
        cipher: st.fields.cipher.v.clone(),
        pinned: st.fields.pinned.v,
        trashed: st.fields.deleted.v.as_deref() == Some("trash"),
        tags,
        attachments: st
            .fields
            .attachments
            .iter()
            .filter(|(_, r)| !r.deleted)
            .map(|(id, _)| id.clone())
            .collect(),
    }
}

/// A note row as the sync engine sees it.
struct LocalNote {
    id: Uuid,
    notebook: Option<Uuid>,
    created: String,
    updated_ms: i64,
    snap: DbSnap,
    /// Tag names as spelled in this library (`snap.tags` is lowercased).
    tag_names: Vec<String>,
    /// Attachments in this library, by id.
    atts: BTreeMap<String, AttRec>,
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}
fn unb64(s: &str) -> Result<Vec<u8>> {
    base64::engine::general_purpose::STANDARD
        .decode(s)
        .map_err(err)
}

fn sorted_names(mut v: Vec<String>) -> Vec<String> {
    v.sort_by_key(|t| t.to_lowercase());
    v.dedup_by_key(|t| t.to_lowercase());
    v
}

fn lower(v: &[String]) -> Vec<String> {
    v.iter().map(|t| t.to_lowercase()).collect()
}

/// Notes in the library, or the one note `only`.
fn read_local_notes(conn: &Connection, only: Option<Uuid>) -> Result<Vec<LocalNote>> {
    let mut tags: HashMap<Uuid, Vec<String>> = HashMap::new();
    {
        let sql = format!(
            "SELECT nt.note_id, t.name FROM note_tags nt JOIN tags t ON t.id = nt.tag_id WHERE t.deleted_at IS NULL{}",
            if only.is_some() { " AND nt.note_id = ?1" } else { "" }
        );
        let mut st = conn.prepare(&sql).map_err(err)?;
        let map = |r: &rusqlite::Row<'_>| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?));
        let rows: Vec<(Vec<u8>, String)> = match only {
            Some(id) => st
                .query_map(params![id.as_bytes()], map)
                .map_err(err)?
                .collect::<std::result::Result<_, _>>()
                .map_err(err)?,
            None => st
                .query_map([], map)
                .map_err(err)?
                .collect::<std::result::Result<_, _>>()
                .map_err(err)?,
        };
        for (id, name) in rows {
            if let Ok(id) = Uuid::from_slice(&id) {
                tags.entry(id).or_default().push(name);
            }
        }
    }
    let mut atts: HashMap<Uuid, BTreeMap<String, AttRec>> = HashMap::new();
    {
        let sql = format!(
            "SELECT id, note_id, hash, mime, size, filename, created FROM attachments WHERE note_id IS NOT NULL{}",
            if only.is_some() { " AND note_id = ?1" } else { "" }
        );
        let mut st = conn.prepare(&sql).map_err(err)?;
        type ARow = (Vec<u8>, Vec<u8>, String, String, i64, String, String);
        let map = |r: &rusqlite::Row<'_>| -> rusqlite::Result<ARow> {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        };
        let rows: Vec<ARow> = match only {
            Some(id) => st
                .query_map(params![id.as_bytes()], map)
                .map_err(err)?
                .collect::<std::result::Result<_, _>>()
                .map_err(err)?,
            None => st
                .query_map([], map)
                .map_err(err)?
                .collect::<std::result::Result<_, _>>()
                .map_err(err)?,
        };
        for (id, note, hash, mime, size, filename, created) in rows {
            let (Ok(id), Ok(note)) = (Uuid::from_slice(&id), Uuid::from_slice(&note)) else {
                continue;
            };
            atts.entry(note).or_default().insert(
                id.to_string(),
                AttRec {
                    hash,
                    mime,
                    size: size.max(0) as u64,
                    filename,
                    created,
                    deleted: false,
                },
            );
        }
    }
    let sql = format!(
        "SELECT id, notebook_id, title, body_ydoc, created, updated, pinned, encrypted, deleted_at FROM notes{}",
        if only.is_some() { " WHERE id = ?1" } else { "" }
    );
    let mut st = conn.prepare(&sql).map_err(err)?;
    type Row = (
        Vec<u8>,
        Option<Vec<u8>>,
        String,
        Vec<u8>,
        String,
        String,
        bool,
        bool,
        Option<String>,
    );
    let map = |r: &rusqlite::Row<'_>| -> rusqlite::Result<Row> {
        Ok((
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
            r.get::<_, i64>(6)? != 0,
            r.get::<_, i64>(7)? != 0,
            r.get(8)?,
        ))
    };
    let rows: Vec<Row> = match only {
        Some(id) => st
            .query_map(params![id.as_bytes()], map)
            .map_err(err)?
            .collect::<std::result::Result<_, _>>()
            .map_err(err)?,
        None => st
            .query_map([], map)
            .map_err(err)?
            .collect::<std::result::Result<_, _>>()
            .map_err(err)?,
    };
    let mut out = Vec::with_capacity(rows.len());
    for (id, nb, title, body, created, updated, pinned, encrypted, deleted) in rows {
        let Ok(id) = Uuid::from_slice(&id) else {
            continue;
        };
        let nb = nb.and_then(|b| Uuid::from_slice(&b).ok());
        let updated_ms = chrono::DateTime::parse_from_rfc3339(&updated)
            .map(|d| d.timestamp_millis())
            .unwrap_or(0);
        let tag_names = sorted_names(tags.remove(&id).unwrap_or_default());
        let note_atts = atts.remove(&id).unwrap_or_default();
        let snap = DbSnap {
            title,
            body: if encrypted {
                None
            } else {
                Some(String::from_utf8_lossy(&body).into_owned())
            },
            cipher: if encrypted { Some(b64(&body)) } else { None },
            pinned,
            trashed: deleted.is_some(),
            tags: lower(&tag_names),
            attachments: note_atts.keys().cloned().collect(),
        };
        out.push(LocalNote {
            id,
            notebook: nb,
            created,
            updated_ms,
            snap,
            tag_names,
            atts: note_atts,
        });
    }
    Ok(out)
}

fn read_local_note(conn: &Connection, id: Uuid) -> Result<Option<LocalNote>> {
    Ok(read_local_notes(conn, Some(id))?.into_iter().next())
}

/// Plain text for search and previews (block tags become line breaks).
pub fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut tag = String::new();
    for c in html.chars() {
        if in_tag {
            if c == '>' {
                in_tag = false;
                let name = tag
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(
                    name.as_str(),
                    "p" | "br"
                        | "div"
                        | "li"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "tr"
                        | "blockquote"
                        | "pre"
                        | "hr"
                ) && !out.ends_with('\n')
                    && !out.is_empty()
                {
                    out.push('\n');
                }
                tag.clear();
            } else {
                tag.push(c);
            }
        } else if c == '<' {
            in_tag = true;
        } else {
            out.push(c);
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

fn safe_name(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_.,()&'".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let t = cleaned.trim().trim_matches('.').trim().to_string();
    let t: String = t.chars().take(80).collect();
    if t.is_empty() {
        "Notebook".into()
    } else {
        t
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or("bad path")?;
    std::fs::create_dir_all(dir).map_err(err)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("bad path")?;
    let tmp = dir.join(format!(".{name}.tmp"));
    std::fs::write(&tmp, data).map_err(err)?;
    std::fs::rename(&tmp, path)
        .or_else(|_| {
            std::fs::copy(&tmp, path)
                .map(|_| ())
                .and_then(|_| std::fs::remove_file(&tmp))
        })
        .map_err(err)
}

fn file_stamp(m: &std::fs::Metadata) -> String {
    let t = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{t}:{}", m.len())
}

fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(windows) {
        "Windows"
    } else {
        "Linux"
    }
}

/// Ask iCloud Drive to download a file it has only as a placeholder
/// (`.name.icloud`), so the next pass can read it.
fn request_download(_placeholder: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("brctl")
            .arg("download")
            .arg(_placeholder)
            .spawn();
    }
}

/// Read a notebook marker from a folder, if it is a shared notebook.
pub fn read_marker(folder: &Path) -> Option<NotebookMarker> {
    let s = std::fs::read_to_string(folder.join(MARKER)).ok()?;
    serde_json::from_str(&s).ok()
}

// ── Engine ────────────────────────────────────────────────────────────────

/// Sync engine for one Jotly library. Not thread-safe: keep it behind a mutex.
pub struct Engine {
    db_path: PathBuf,
    /// This library's attachment store (`jotly_store::BlobStore` root).
    blob_root: PathBuf,
    state: Connection,
    device_id: String,
    device_name: String,
    hlc: i64,
    links: Vec<Link>,
    notes: HashMap<Uuid, NoteState>,
    seen: HashMap<String, String>,
    placeholders: HashSet<PathBuf>,
    last_scan: Option<std::time::Instant>,
}

impl Engine {
    /// `data_dir` holds the sync state (`folder-sync.db`); `db_path` is the library.
    pub fn open(
        data_dir: &Path,
        db_path: &Path,
        blob_root: &Path,
        device_id: &str,
        device_name: &str,
    ) -> Result<Self> {
        std::fs::create_dir_all(data_dir).map_err(err)?;
        let state = Connection::open(data_dir.join(STATE_DB)).map_err(err)?;
        state
            .execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE IF NOT EXISTS links (notebook_id TEXT PRIMARY KEY, folder TEXT NOT NULL, linked_at TEXT NOT NULL,
                    name TEXT NOT NULL DEFAULT '', name_t TEXT NOT NULL DEFAULT '', db_name TEXT);
                 CREATE TABLE IF NOT EXISTS notes (note_id TEXT PRIMARY KEY, notebook_id TEXT NOT NULL, created TEXT NOT NULL,
                    doc BLOB NOT NULL, fields TEXT NOT NULL, db TEXT, detached INTEGER NOT NULL DEFAULT 0,
                    dirty INTEGER NOT NULL DEFAULT 0, written TEXT);
                 CREATE TABLE IF NOT EXISTS seen (path TEXT PRIMARY KEY, stamp TEXT NOT NULL);
                 CREATE TABLE IF NOT EXISTS kv (k TEXT PRIMARY KEY, v TEXT NOT NULL);",
            )
            .map_err(err)?;
        let hlc = state
            .query_row("SELECT v FROM kv WHERE k='hlc'", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()
            .map_err(err)?
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let mut links = Vec::new();
        {
            let mut st = state
                .prepare("SELECT notebook_id, folder, linked_at, name, name_t, db_name FROM links")
                .map_err(err)?;
            let rows = st
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<String>>(5)?,
                    ))
                })
                .map_err(err)?;
            for r in rows {
                let (id, folder, linked_at, name, name_t, db_name) = r.map_err(err)?;
                let Ok(id) = Uuid::parse_str(&id) else {
                    continue;
                };
                links.push(Link {
                    notebook_id: id,
                    folder: PathBuf::from(folder),
                    linked_at,
                    name: Lww { v: name, t: name_t },
                    db_name,
                    last_sync: None,
                    last_error: None,
                    last_heartbeat: None,
                    devices: Vec::new(),
                    loaded: false,
                    device_dirty: true,
                });
            }
        }
        Ok(Self {
            db_path: db_path.to_path_buf(),
            blob_root: blob_root.to_path_buf(),
            state,
            device_id: device_id.to_string(),
            device_name: device_name.to_string(),
            hlc,
            links,
            notes: HashMap::new(),
            seen: HashMap::new(),
            placeholders: HashSet::new(),
            last_scan: None,
        })
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// Next clock stamp for a local change.
    fn stamp(&mut self) -> String {
        let now = chrono::Utc::now().timestamp_millis();
        self.hlc = (self.hlc + 1).max(now);
        let _ = self.state.execute(
            "INSERT OR REPLACE INTO kv (k, v) VALUES ('hlc', ?1)",
            params![self.hlc.to_string()],
        );
        format!("{:016}@{}", self.hlc, self.device_id)
    }

    /// Keep our clock ahead of every stamp we have seen.
    fn observe(&mut self, t: &str) {
        if let Some(ms) = t.split('@').next().and_then(|s| s.parse::<i64>().ok()) {
            if ms > self.hlc {
                self.hlc = ms;
            }
        }
    }

    /// The notebook linked to a folder, and whether a note is in a linked notebook.
    pub fn is_linked(&self, notebook_id: Uuid) -> bool {
        self.links.iter().any(|l| l.notebook_id == notebook_id)
    }

    fn open_library(&self) -> Result<Connection> {
        jotly_store::open(&self.db_path).map_err(err)
    }

    /// Share a notebook: create `<cloud_folder>/Jotly/<name>/` and start syncing it.
    /// Returns the notebook folder.
    pub fn link_new(&mut self, notebook_id: Uuid, cloud_folder: &Path) -> Result<PathBuf> {
        if self.is_linked(notebook_id) {
            return Err("This notebook is already synced with a folder.".into());
        }
        let cleaned = clean_path(&cloud_folder.display().to_string());
        let cloud_folder = cleaned.as_path();
        if let Err(e) = std::fs::read_dir(cloud_folder) {
            return Err(explain_io(cloud_folder, &e));
        }
        let lib = self.open_library()?;
        let name: String = lib
            .query_row(
                "SELECT name FROM notebooks WHERE id = ?1 AND deleted_at IS NULL",
                params![notebook_id.as_bytes()],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?
            .ok_or("Notebook not found")?;
        // A folder chosen inside an existing shared notebook is a mistake.
        if read_marker(cloud_folder).is_some() {
            return Err("That folder is already a shared notebook. Use “Open shared notebook” to add it on this computer.".into());
        }
        let parent = if cloud_folder
            .file_name()
            .map(|n| n == APP_DIR)
            .unwrap_or(false)
        {
            cloud_folder.to_path_buf()
        } else {
            cloud_folder.join(APP_DIR)
        };
        let base = safe_name(&name);
        let mut folder = parent.join(&base);
        let mut k = 2;
        while folder.exists() {
            if read_marker(&folder)
                .map(|m| m.notebook_id == notebook_id)
                .unwrap_or(false)
            {
                break; // re-linking the same notebook
            }
            folder = parent.join(format!("{base} ({k})"));
            k += 1;
        }
        std::fs::create_dir_all(folder.join("devices")).map_err(err)?;
        if read_marker(&folder).is_none() {
            let m = NotebookMarker {
                jotly: FORMAT,
                notebook_id,
                name: name.clone(),
                created: chrono::Utc::now().to_rfc3339(),
                created_by: self.device_name.clone(),
            };
            write_atomic(
                &folder.join(MARKER),
                serde_json::to_string_pretty(&m).map_err(err)?.as_bytes(),
            )?;
            let _ = std::fs::write(
                folder.join("README.txt"),
                "This folder is a Jotly notebook that is shared between computers.\r\n\
                 Open it in Jotly with “Open shared notebook…”. Please don't edit or move the files inside by hand.\r\n\
                 Each computer writes only to its own folder under devices/, and Jotly merges them.\r\n",
            );
        }
        let t = self.stamp();
        self.add_link(notebook_id, &folder, Lww { v: name.clone(), t }, Some(name))?;
        Ok(folder)
    }

    /// Open a shared notebook folder on this computer.
    /// `folder` may be the notebook folder itself, or a folder above it (the
    /// cloud folder or its `Jotly` folder) holding exactly one shared notebook.
    pub fn join(&mut self, folder: &Path) -> Result<(Uuid, String)> {
        let folder = clean_path(&folder.display().to_string());
        let folder = folder.as_path();
        if let Err(e) = std::fs::read_dir(folder) {
            return Err(explain_io(folder, &e));
        }
        let picked;
        let folder = if read_marker(folder).is_some() {
            folder
        } else {
            let mut found = quick_notebooks(folder);
            if found.is_empty() {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
                found = find_notebooks(folder, 3, Some(deadline)).0;
            }
            match found.len() {
                0 => return Err(format!(
                    "No shared notebook in {}. A shared notebook is created by sharing a notebook first: on the computer that has your notes, point at the notebook in Jotly's sidebar and click its cloud icon. \
                     When the cloud service has copied the new Jotly folder here, it appears in this list.",
                    folder.display()
                )),
                1 => {
                    picked = found.remove(0);
                    picked.as_path()
                }
                _ => {
                    let names: Vec<String> = found.iter().filter_map(|d| read_marker(d).map(|m| m.name)).collect();
                    return Err(format!("This folder holds several shared notebooks ({}). Pick one from the list.", names.join(", ")));
                }
            }
        };
        let m = read_marker(folder).ok_or("This folder is not a Jotly shared notebook (no jotly-notebook.json). If it was just created on another computer, wait for the cloud service to finish downloading it.")?;
        if m.jotly > FORMAT {
            return Err(
                "This notebook was made by a newer Jotly. Update Jotly on this computer first."
                    .into(),
            );
        }
        if let Some(l) = self.links.iter().find(|l| l.notebook_id == m.notebook_id) {
            if l.folder == folder {
                return Ok((m.notebook_id, m.name));
            }
            return Err(format!(
                "This notebook is already synced with {}",
                l.folder.display()
            ));
        }
        let lib = self.open_library()?;
        let existing: Option<(String, Option<String>)> = lib
            .query_row(
                "SELECT name, deleted_at FROM notebooks WHERE id = ?1",
                params![m.notebook_id.as_bytes()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?;
        let now = chrono::Utc::now().to_rfc3339();
        let db_name = match existing {
            Some((name, deleted)) => {
                if deleted.is_some() {
                    lib.execute(
                        "UPDATE notebooks SET deleted_at = NULL WHERE id = ?1",
                        params![m.notebook_id.as_bytes()],
                    )
                    .map_err(err)?;
                }
                name
            }
            None => {
                lib.execute(
                    "INSERT INTO notebooks (id, name, created, updated) VALUES (?1, ?2, ?3, ?3)",
                    params![m.notebook_id.as_bytes(), m.name, now],
                )
                .map_err(err)?;
                m.name.clone()
            }
        };
        // The name comes from the folder; the oldest stamp loses to any rename.
        self.add_link(
            m.notebook_id,
            folder,
            Lww {
                v: m.name.clone(),
                t: String::new(),
            },
            Some(db_name),
        )?;
        Ok((m.notebook_id, m.name))
    }

    fn add_link(
        &mut self,
        notebook_id: Uuid,
        folder: &Path,
        name: Lww<String>,
        db_name: Option<String>,
    ) -> Result<()> {
        let linked_at = chrono::Utc::now().to_rfc3339();
        self.state
            .execute(
                "INSERT OR REPLACE INTO links (notebook_id, folder, linked_at, name, name_t, db_name) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![notebook_id.to_string(), folder.display().to_string(), linked_at, name.v, name.t, db_name],
            )
            .map_err(err)?;
        self.links.push(Link {
            notebook_id,
            folder: folder.to_path_buf(),
            linked_at,
            name,
            db_name,
            last_sync: None,
            last_error: None,
            last_heartbeat: None,
            devices: Vec::new(),
            loaded: false,
            device_dirty: true,
        });
        Ok(())
    }

    /// Stop syncing a notebook on this computer. The notebook and its notes
    /// stay in the library, and the folder stays as it is for other computers.
    pub fn unlink(&mut self, notebook_id: Uuid) -> Result<()> {
        let id = notebook_id.to_string();
        self.state
            .execute("DELETE FROM links WHERE notebook_id = ?1", params![id])
            .map_err(err)?;
        self.state
            .execute("DELETE FROM notes WHERE notebook_id = ?1", params![id])
            .map_err(err)?;
        if let Some(l) = self.links.iter().find(|l| l.notebook_id == notebook_id) {
            let prefix = l.folder.display().to_string();
            self.seen.retain(|k, _| !k.starts_with(&prefix));
            let _ = self.state.execute(
                "DELETE FROM seen WHERE substr(path, 1, length(?1)) = ?1",
                params![prefix],
            );
        }
        self.links.retain(|l| l.notebook_id != notebook_id);
        self.notes.retain(|_, s| s.notebook != notebook_id);
        Ok(())
    }

    /// The library file was replaced (for example restored from a backup).
    /// Forget what this computer last synced, so an older restored note is
    /// not sent out as a new edit: for each note the newer side wins.
    pub fn library_replaced(&mut self) {
        let nbs: Vec<Uuid> = self.links.iter().map(|l| l.notebook_id).collect();
        for nb in nbs {
            if let Some(i) = self.links.iter().position(|l| l.notebook_id == nb) {
                if !self.links[i].loaded && self.load_link_state(nb).is_ok() {
                    self.links[i].loaded = true;
                }
                self.links[i].db_name = None;
            }
        }
        for s in self.notes.values_mut() {
            s.db = None;
            s.changed = true;
        }
        self.last_scan = None;
    }

    pub fn status(&self) -> Vec<LinkStatus> {
        let lib = self.open_library().ok();
        self.links
            .iter()
            .map(|l| {
                let name = lib
                    .as_ref()
                    .and_then(|c| {
                        c.query_row(
                            "SELECT name FROM notebooks WHERE id = ?1",
                            params![l.notebook_id.as_bytes()],
                            |r| r.get::<_, String>(0),
                        )
                        .ok()
                    })
                    .unwrap_or_else(|| l.name.v.clone());
                LinkStatus {
                    notebook_id: l.notebook_id.to_string(),
                    notebook_name: name,
                    folder: l.folder.display().to_string(),
                    linked_at: l.linked_at.clone(),
                    last_sync: l.last_sync.clone(),
                    last_error: l.last_error.clone(),
                    notes: self
                        .notes
                        .values()
                        .filter(|s| {
                            s.notebook == l.notebook_id
                                && !s.detached
                                && s.fields.deleted.v.is_none()
                        })
                        .count(),
                    devices: l.devices.clone(),
                }
            })
            .collect()
    }

    /// Notebooks this computer already syncs.
    pub fn linked_notebooks(&self) -> Vec<Uuid> {
        self.links.iter().map(|l| l.notebook_id).collect()
    }

    /// Shared notebooks in the given cloud folders; see [`discover_into`].
    pub fn discover(&self, roots: &[(String, PathBuf)]) -> Discovery {
        let out = std::sync::Mutex::new(Discovery::default());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        discover_into(roots, &self.linked_notebooks(), deadline, &out);
        out.into_inner().unwrap_or_else(|p| p.into_inner())
    }

    fn load_link_state(&mut self, nb: Uuid) -> Result<()> {
        let mut st = self
            .state
            .prepare("SELECT note_id, created, doc, fields, db, detached, dirty, written FROM notes WHERE notebook_id = ?1")
            .map_err(err)?;
        let rows = st
            .query_map(params![nb.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, i64>(5)? != 0,
                    r.get::<_, i64>(6)? != 0,
                    r.get::<_, Option<String>>(7)?,
                ))
            })
            .map_err(err)?;
        let mut loaded = Vec::new();
        for r in rows {
            let (id, created, doc, fields, db, detached, dirty, written) = r.map_err(err)?;
            let Ok(id) = Uuid::parse_str(&id) else {
                continue;
            };
            let Ok(fields) = serde_json::from_str::<Fields>(&fields) else {
                continue;
            };
            let d = load_doc(&doc)?;
            loaded.push((
                id,
                NoteState {
                    notebook: nb,
                    created,
                    text: doc_text(&d),
                    doc,
                    fields,
                    db: db.and_then(|s| serde_json::from_str(&s).ok()),
                    detached,
                    dirty,
                    written,
                    changed: false,
                },
            ));
        }
        drop(st);
        for (id, s) in loaded {
            self.notes.insert(id, s);
        }
        let prefix_rows: Vec<(String, String)> = {
            let mut st = self
                .state
                .prepare("SELECT path, stamp FROM seen")
                .map_err(err)?;
            let rows = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(err)?;
            rows.collect::<std::result::Result<_, _>>().map_err(err)?
        };
        for (p, s) in prefix_rows {
            self.seen.insert(p, s);
        }
        Ok(())
    }

    fn save_note_state(&self, id: Uuid, s: &NoteState) -> Result<()> {
        self.state
            .execute(
                "INSERT OR REPLACE INTO notes (note_id, notebook_id, created, doc, fields, db, detached, dirty, written) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    id.to_string(),
                    s.notebook.to_string(),
                    s.created,
                    s.doc,
                    serde_json::to_string(&s.fields).map_err(err)?,
                    s.db.as_ref().map(serde_json::to_string).transpose().map_err(err)?,
                    s.detached as i64,
                    s.dirty as i64,
                    s.written,
                ],
            )
            .map_err(err)?;
        Ok(())
    }

    fn mark_seen(&mut self, path: &Path, stamp: String) {
        let key = path.display().to_string();
        let _ = self.state.execute(
            "INSERT OR REPLACE INTO seen (path, stamp) VALUES (?1, ?2)",
            params![key, stamp],
        );
        self.seen.insert(key, stamp);
    }

    /// Sync every linked notebook once. `local_changed` says the app just
    /// saved something; the library is also rescanned every 15 seconds and
    /// whenever the folder brought changes, so edits from any path are seen.
    pub fn tick(&mut self, local_changed: bool) -> SyncReport {
        let mut report = SyncReport::default();
        if self.links.is_empty() {
            return report;
        }
        let scan = local_changed
            || self
                .last_scan
                .map(|t| t.elapsed().as_secs() >= 15)
                .unwrap_or(true);
        if scan {
            self.last_scan = Some(std::time::Instant::now());
        }
        let ids: Vec<Uuid> = self.links.iter().map(|l| l.notebook_id).collect();
        for nb in ids {
            let Some(i) = self.links.iter().position(|l| l.notebook_id == nb) else {
                continue;
            };
            match self.sync_link(i, scan, &mut report) {
                Ok(()) => {
                    if let Some(l) = self.links.iter_mut().find(|l| l.notebook_id == nb) {
                        l.last_sync = Some(chrono::Utc::now().to_rfc3339());
                        l.last_error = None;
                    }
                }
                Err(e) => {
                    tracing::warn!("folder sync of notebook {nb} failed: {e}");
                    if let Some(l) = self.links.iter_mut().find(|l| l.notebook_id == nb) {
                        l.last_error = Some(e.clone());
                    }
                    report.errors.push(e);
                }
            }
        }
        report
    }

    /// Read every computer's files for a notebook and merge them into the
    /// state. Returns true when anything new arrived.
    fn import_folder(&mut self, idx: usize) -> Result<bool> {
        let nb = self.links[idx].notebook_id;
        let devices_dir = self.links[idx].folder.join("devices");
        let me = self.device_id.clone();
        let mut arrived = false;
        let mut devices: Vec<DeviceSeen> = Vec::new();
        let mut names: Vec<Lww<String>> = Vec::new();
        let dev_dirs: Vec<PathBuf> = std::fs::read_dir(&devices_dir)
            .map_err(err)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        for dev in dev_dirs {
            let dev_id = dev
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let is_me = dev_id == me;
            if let Ok(rd) = std::fs::read_dir(&dev) {
                for e in rd.flatten() {
                    let p = e.path();
                    let fname = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if !(fname.starts_with("device") && fname.ends_with(".json")) {
                        continue;
                    }
                    if let Some(d) = std::fs::read_to_string(&p)
                        .ok()
                        .and_then(|s| serde_json::from_str::<DeviceFile>(&s).ok())
                    {
                        names.push(d.notebook_name.clone());
                        if !devices.iter().any(|x| x.device_id == d.device_id) {
                            devices.push(DeviceSeen {
                                this_device: d.device_id == me,
                                device_id: d.device_id,
                                name: d.name,
                                platform: d.platform,
                                last_seen: d.last_seen,
                            });
                        }
                    }
                    if is_me && fname != "device.json" {
                        let _ = std::fs::remove_file(&p); // a conflict copy of our own device file
                    }
                }
            }
            let Ok(rd) = std::fs::read_dir(dev.join("notes")) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                let fname = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if fname.starts_with('.') {
                    // iCloud Drive keeps files it hasn't downloaded as ".name.icloud".
                    if fname.ends_with(".icloud") && self.placeholders.insert(p.clone()) {
                        request_download(&p);
                    }
                    continue;
                }
                if !fname.ends_with(".json") {
                    continue;
                }
                let Ok(meta) = e.metadata() else { continue };
                let stamp = file_stamp(&meta);
                let key = p.display().to_string();
                if self.seen.get(&key) == Some(&stamp) {
                    continue;
                }
                let canonical = Uuid::parse_str(fname.trim_end_matches(".json")).is_ok();
                let Some(file) = std::fs::read_to_string(&p)
                    .ok()
                    .and_then(|s| serde_json::from_str::<NoteFile>(&s).ok())
                else {
                    continue; // still downloading or partly written: try again on the next pass
                };
                if file.notebook != nb || file.jotly > FORMAT {
                    self.mark_seen(&p, stamp);
                    continue;
                }
                let Ok(body) = unb64(&file.body) else {
                    self.mark_seen(&p, stamp);
                    continue;
                };
                self.observe(file.fields.max_t());
                match self.notes.get_mut(&file.note) {
                    Some(st) => {
                        let a = match st.merge_body(&body) {
                            Ok(a) => a,
                            Err(e) => {
                                tracing::warn!(
                                    "skipping unreadable note file {}: {e}",
                                    p.display()
                                );
                                self.mark_seen(&p, stamp);
                                continue;
                            }
                        };
                        let b = st.fields.merge(&file.fields);
                        if a || b {
                            st.changed = true;
                            arrived = true;
                        }
                    }
                    None => {
                        let Ok(d) = load_doc(&body) else {
                            self.mark_seen(&p, stamp);
                            continue;
                        };
                        arrived = true;
                        self.notes.insert(
                            file.note,
                            NoteState {
                                notebook: nb,
                                created: file.created.clone(),
                                text: doc_text(&d),
                                doc: body,
                                fields: file.fields.clone(),
                                db: None,
                                detached: false,
                                dirty: false,
                                written: None,
                                changed: true,
                            },
                        );
                    }
                }
                if is_me && !canonical {
                    // A conflict copy of one of our own files, merged above: rewrite
                    // our file with everything and remove the copy.
                    let _ = std::fs::remove_file(&p);
                    if let Some(st) = self.notes.get_mut(&file.note) {
                        st.dirty = true;
                    }
                    continue;
                }
                self.mark_seen(&p, stamp);
            }
        }
        devices.sort_by(|a, b| b.this_device.cmp(&a.this_device).then(a.name.cmp(&b.name)));
        self.links[idx].devices = devices;
        for n in &names {
            self.observe(&n.t);
            if self.links[idx].name.merge(n) {
                self.links[idx].device_dirty = true;
            }
        }
        Ok(arrived)
    }

    fn sync_link(&mut self, idx: usize, scan: bool, report: &mut SyncReport) -> Result<()> {
        let nb = self.links[idx].notebook_id;
        let folder = self.links[idx].folder.clone();
        if !self.links[idx].loaded {
            self.load_link_state(nb)?;
            self.links[idx].loaded = true;
        }
        let lib = self.open_library()?;
        // Notebook deleted on this computer: stop syncing it here.
        let nb_row: Option<(String, Option<String>)> = lib
            .query_row(
                "SELECT name, deleted_at FROM notebooks WHERE id = ?1",
                params![nb.as_bytes()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?;
        let local_name = match nb_row {
            Some((name, None)) => name,
            _ => {
                self.unlink(nb)?;
                report.notebooks_changed = true;
                return Ok(());
            }
        };
        if !folder.is_dir() {
            return Err(format!("Folder not available: {}. Check that the cloud drive app is running and signed in.", folder.display()));
        }
        let me = self.device_id.clone();
        let devices_dir = folder.join("devices");
        let my_notes = devices_dir.join(&me).join("notes");
        std::fs::create_dir_all(&my_notes).map_err(err)?;

        // A. Everyone's files into the state.
        let arrived = self.import_folder(idx)?;

        // Notebook name: a local rename wins over older names.
        if self.links[idx].db_name.as_deref() != Some(local_name.as_str()) {
            let t = self.stamp();
            self.links[idx].name = Lww {
                v: local_name.clone(),
                t,
            };
            self.links[idx].device_dirty = true;
        }
        let want = self.links[idx].name.v.clone();
        if !want.trim().is_empty() && want != local_name {
            lib.execute(
                "UPDATE notebooks SET name = ?2, updated = ?3 WHERE id = ?1",
                params![nb.as_bytes(), want, chrono::Utc::now().to_rfc3339()],
            )
            .map_err(err)?;
            report.notebooks_changed = true;
        }
        if self.links[idx].db_name.as_deref() != Some(want.as_str()) {
            self.links[idx].db_name = Some(want);
            self.links[idx].device_dirty = true;
        }

        // B. Local changes since the last pass.
        if scan || arrived {
            let locals = read_local_notes(&lib, None)?;
            let present: HashSet<Uuid> = locals.iter().map(|n| n.id).collect();
            let elsewhere: HashSet<Uuid> = locals
                .iter()
                .filter(|n| n.notebook != Some(nb))
                .map(|n| n.id)
                .collect();
            let mut in_nb: HashSet<Uuid> = HashSet::new();
            for ln in locals.into_iter().filter(|n| n.notebook == Some(nb)) {
                in_nb.insert(ln.id);
                self.export_local(nb, ln)?;
            }
            let tracked: Vec<Uuid> = self
                .notes
                .iter()
                .filter(|(_, s)| s.notebook == nb)
                .map(|(id, _)| *id)
                .collect();
            for id in tracked {
                if in_nb.contains(&id) {
                    continue;
                }
                let s = self.notes.get(&id).unwrap();
                if s.detached {
                    // Restored on another computer after it left this notebook here.
                    if s.fields.deleted.v.is_none() && !present.contains(&id) {
                        let s = self.notes.get_mut(&id).unwrap();
                        s.detached = false;
                        s.db = None;
                        s.changed = true;
                    }
                    continue;
                }
                if s.db.is_none() {
                    if elsewhere.contains(&id) {
                        // Arrived from the folder, but this computer keeps it in another notebook.
                        let s = self.notes.get_mut(&id).unwrap();
                        s.detached = true;
                        s.changed = true;
                    }
                    continue; // otherwise created in step C
                }
                // Moved to another notebook (into the others' trash) or deleted for good here.
                let t = self.stamp();
                let s = self.notes.get_mut(&id).unwrap();
                s.fields.deleted = Lww {
                    v: Some(if elsewhere.contains(&id) {
                        "trash".into()
                    } else {
                        "purged".into()
                    }),
                    t,
                };
                s.detached = true;
                s.dirty = true;
                s.changed = true;
            }
        }

        // C. Merged changes into the local library.
        let ids: Vec<Uuid> = self
            .notes
            .iter()
            .filter(|(_, s)| s.notebook == nb && !s.detached)
            .map(|(id, _)| *id)
            .collect();
        let mut tag_ids: Option<HashMap<String, Uuid>> = None;
        for id in ids {
            let s = self.notes.get(&id).unwrap();
            let want = desired(s);
            let purge = s.fields.deleted.v.as_deref() == Some("purged");
            if !purge && s.db.as_ref() == Some(&want) {
                continue;
            }
            // Write only when the row is still as last seen. A save that raced
            // this pass is picked up and merged on the next one.
            let current = read_local_note(&lib, id)?;
            if let Some(c) = &current {
                if c.notebook != Some(nb) || Some(&c.snap) != s.db.as_ref() {
                    continue;
                }
            }
            if purge {
                if current.is_some() {
                    lib.execute("DELETE FROM notes WHERE id = ?1", params![id.as_bytes()])
                        .map_err(err)?;
                    report.changed_notes.push(id.to_string());
                }
                let s = self.notes.get_mut(&id).unwrap();
                s.detached = true;
                s.db = None;
                s.changed = true;
                continue;
            }
            if tag_ids.is_none() {
                tag_ids = Some(load_tag_ids(&lib)?);
            }
            let tmap = tag_ids.as_mut().unwrap();
            let updated = s
                .fields
                .max_t()
                .split('@')
                .next()
                .and_then(|m| m.parse::<i64>().ok())
                .and_then(chrono::DateTime::from_timestamp_millis)
                .unwrap_or_else(chrono::Utc::now);
            let (body, text, encrypted) = match &want.cipher {
                Some(c) => (unb64(c)?, String::new(), true),
                None => {
                    let html = want.body.clone().unwrap_or_default();
                    let t = html_to_text(&html);
                    (html.into_bytes(), t, false)
                }
            };
            let deleted_at: Option<String> = if want.trashed {
                Some(chrono::Utc::now().to_rfc3339())
            } else {
                None
            };
            let current_snap = current.as_ref().map(|c| c.snap.clone());
            let note_changed = current_snap
                .as_ref()
                .map(|c| !c.same_note(&want))
                .unwrap_or(true);
            let tx = lib.unchecked_transaction().map_err(err)?;
            if !note_changed {
                // Only attachments differ: leave the note row alone.
            } else if current.is_some() {
                tx.execute(
                    "UPDATE notes SET title = ?2, body_ydoc = ?3, body_text = ?4, updated = ?5, pinned = ?6, encrypted = ?7,
                        deleted_at = CASE WHEN ?8 IS NULL THEN NULL ELSE COALESCE(deleted_at, ?8) END WHERE id = ?1",
                    params![id.as_bytes(), want.title, body, text, updated.to_rfc3339(), want.pinned as i32, encrypted as i32, deleted_at],
                )
                .map_err(err)?;
            } else {
                tx.execute(
                    "INSERT INTO notes (id, notebook_id, title, body_ydoc, body_text, created, updated, pinned, encrypted, deleted_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![id.as_bytes(), nb.as_bytes(), want.title, body, text, s.created, updated.to_rfc3339(), want.pinned as i32, encrypted as i32, deleted_at],
                )
                .map_err(err)?;
            }
            let cur_tags = current
                .as_ref()
                .map(|c| c.snap.tags.clone())
                .unwrap_or_default();
            if note_changed && cur_tags != want.tags {
                tx.execute(
                    "DELETE FROM note_tags WHERE note_id = ?1",
                    params![id.as_bytes()],
                )
                .map_err(err)?;
                for name in sorted_names(s.fields.tags.v.clone()) {
                    let key = name.to_lowercase();
                    let tid = match tmap.get(&key) {
                        Some(t) => *t,
                        None => {
                            let tid = Uuid::now_v7();
                            let now = chrono::Utc::now().to_rfc3339();
                            tx.execute("INSERT INTO tags (id, name, created, updated) VALUES (?1, ?2, ?3, ?3)", params![tid.as_bytes(), name, now]).map_err(err)?;
                            tmap.insert(key, tid);
                            tid
                        }
                    };
                    tx.execute(
                        "INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?1, ?2)",
                        params![id.as_bytes(), tid.as_bytes()],
                    )
                    .map_err(err)?;
                }
                report.tags_changed = true;
            }
            // Attachments: add the ones whose file has arrived, remove deleted ones.
            let have: Vec<String> = current_snap
                .as_ref()
                .map(|c| c.attachments.clone())
                .unwrap_or_default();
            let mut actual: std::collections::BTreeSet<String> = have.iter().cloned().collect();
            for aid in &want.attachments {
                if actual.contains(aid) {
                    continue;
                }
                let (Some(rec), Ok(auuid)) = (s.fields.attachments.get(aid), Uuid::parse_str(aid))
                else {
                    continue;
                };
                if !fetch_blob(&self.blob_root, &folder, &rec.hash) {
                    continue; // still uploading or downloading: next pass
                }
                let ocr = if rec.mime.starts_with("image/") || rec.mime == "application/pdf" {
                    "pending"
                } else {
                    "skipped"
                };
                tx.execute(
                    "INSERT OR IGNORE INTO attachments (id, note_id, hash, mime, size, filename, ocr_text, ocr_status, created)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8)",
                    params![auuid.as_bytes(), id.as_bytes(), rec.hash, rec.mime, rec.size as i64, rec.filename, ocr, rec.created],
                )
                .map_err(err)?;
                actual.insert(aid.clone());
            }
            for aid in &have {
                if !want.attachments.contains(aid) {
                    if let Ok(auuid) = Uuid::parse_str(aid) {
                        tx.execute(
                            "DELETE FROM attachments WHERE id = ?1",
                            params![auuid.as_bytes()],
                        )
                        .map_err(err)?;
                    }
                    actual.remove(aid);
                }
            }
            tx.commit().map_err(err)?;
            let actual: Vec<String> = actual.into_iter().collect();
            let atts_changed = actual != have;
            let mut now_db = want;
            now_db.attachments = actual;
            let s = self.notes.get_mut(&id).unwrap();
            if s.db.as_ref() != Some(&now_db) {
                s.db = Some(now_db);
                s.changed = true;
            }
            if note_changed || atts_changed {
                report.changed_notes.push(id.to_string());
            }
        }

        // D. This computer's files.
        let ids: Vec<Uuid> = self
            .notes
            .iter()
            .filter(|(_, s)| s.notebook == nb && s.dirty)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let s = self.notes.get(&id).unwrap();
            for rec in s.fields.attachments.values().filter(|r| !r.deleted) {
                if let Err(e) = upload_blob(&self.blob_root, &folder, &rec.hash) {
                    tracing::warn!(
                        "could not copy attachment {} to the shared folder: {e}",
                        rec.filename
                    );
                }
            }
            let file = NoteFile {
                jotly: FORMAT,
                note: id,
                notebook: nb,
                created: s.created.clone(),
                device: me.clone(),
                fields: s.fields.clone(),
                body: b64(&s.doc),
            };
            let json = serde_json::to_string(&file).map_err(err)?;
            let hash = blake3::hash(json.as_bytes()).to_hex().to_string();
            let path = my_notes.join(format!("{id}.json"));
            if s.written.as_deref() != Some(hash.as_str()) || !path.exists() {
                write_atomic(&path, json.as_bytes())?;
                if let Ok(m) = std::fs::metadata(&path) {
                    self.mark_seen(&path, file_stamp(&m));
                }
            }
            let s = self.notes.get_mut(&id).unwrap();
            s.written = Some(hash);
            s.dirty = false;
            s.changed = true;
        }

        // E. Heartbeat, computer name and notebook name.
        let now = chrono::Utc::now();
        let due = self.links[idx]
            .last_heartbeat
            .map(|t| (now - t).num_seconds() >= HEARTBEAT_SECS)
            .unwrap_or(true);
        if due || self.links[idx].device_dirty {
            let d = DeviceFile {
                jotly: FORMAT,
                device_id: me.clone(),
                name: self.device_name.clone(),
                platform: platform().into(),
                last_seen: now.to_rfc3339(),
                notebook_name: self.links[idx].name.clone(),
            };
            write_atomic(
                &devices_dir.join(&me).join("device.json"),
                serde_json::to_string_pretty(&d).map_err(err)?.as_bytes(),
            )?;
            self.links[idx].last_heartbeat = Some(now);
            self.links[idx].device_dirty = false;
            let l = &self.links[idx];
            self.state
                .execute(
                    "UPDATE links SET name = ?2, name_t = ?3, db_name = ?4 WHERE notebook_id = ?1",
                    params![nb.to_string(), l.name.v, l.name.t, l.db_name],
                )
                .map_err(err)?;
            let link = &mut self.links[idx];
            match link.devices.iter_mut().find(|x| x.this_device) {
                Some(d) => d.last_seen = now.to_rfc3339(),
                None => link.devices.insert(
                    0,
                    DeviceSeen {
                        device_id: me.clone(),
                        name: self.device_name.clone(),
                        platform: platform().into(),
                        last_seen: now.to_rfc3339(),
                        this_device: true,
                    },
                ),
            }
        }

        // Save the state of the notes this pass touched.
        let touched: Vec<Uuid> = self
            .notes
            .iter()
            .filter(|(_, s)| s.notebook == nb && s.changed)
            .map(|(id, _)| *id)
            .collect();
        if !touched.is_empty() {
            let tx = self.state.unchecked_transaction().map_err(err)?;
            for id in &touched {
                let s = self.notes.get(id).unwrap();
                self.save_note_state(*id, s)?;
            }
            tx.commit().map_err(err)?;
            for id in &touched {
                if let Some(s) = self.notes.get_mut(id) {
                    s.changed = false;
                }
            }
        }
        Ok(())
    }

    /// Fold one local note's current values into the shared state.
    fn export_local(&mut self, nb: Uuid, ln: LocalNote) -> Result<()> {
        let id = ln.id;
        if !self.notes.contains_key(&id) {
            // New on this computer, or the notebook was just shared.
            let t = self.stamp();
            let doc = new_doc();
            doc_set(&doc, "", ln.snap.body.as_deref().unwrap_or(""));
            let fields = Fields {
                title: Lww {
                    v: ln.snap.title.clone(),
                    t: t.clone(),
                },
                pinned: Lww {
                    v: ln.snap.pinned,
                    t: t.clone(),
                },
                deleted: Lww {
                    v: if ln.snap.trashed {
                        Some("trash".into())
                    } else {
                        None
                    },
                    t: t.clone(),
                },
                tags: Lww {
                    v: ln.tag_names.clone(),
                    t: t.clone(),
                },
                cipher: Lww {
                    v: ln.snap.cipher.clone(),
                    t: t.clone(),
                },
                edited: t,
                attachments: ln.atts.clone(),
            };
            self.notes.insert(
                id,
                NoteState {
                    notebook: nb,
                    created: ln.created.clone(),
                    text: doc_text(&doc),
                    doc: doc_bytes(&doc),
                    fields,
                    db: Some(ln.snap),
                    detached: false,
                    dirty: true,
                    written: None,
                    changed: true,
                },
            );
            return Ok(());
        }
        let s = self.notes.get_mut(&id).unwrap();
        if s.detached || s.notebook != nb {
            // Moved (back) into the shared notebook here: this computer's
            // values win, and it leaves the trash on the others unless it is
            // in the trash here too.
            s.notebook = nb;
            s.detached = false;
            let mut base = desired(s);
            base.trashed = !ln.snap.trashed; // force the trash state to be written
            s.db = Some(base);
            s.changed = true;
        } else if s.db.is_none() {
            // The note is in this library and arrived from the folder before
            // this computer synced it (for example after restoring a backup).
            // The newer side wins; the older side's text is replaced.
            let remote_ms = s
                .fields
                .max_t()
                .split('@')
                .next()
                .and_then(|m| m.parse::<i64>().ok())
                .unwrap_or(0);
            s.changed = true;
            if ln.updated_ms > remote_ms {
                s.db = Some(desired(s));
            } else {
                s.db = Some(ln.snap);
                return Ok(()); // the folder's version is written to the library in step C
            }
        }
        let snap = s.db.clone().unwrap_or_default();
        let cur = &ln.snap;
        if *cur == snap {
            return Ok(());
        }
        let t = self.stamp();
        let s = self.notes.get_mut(&id).unwrap();
        if cur.title != snap.title {
            s.fields.title = Lww {
                v: cur.title.clone(),
                t: t.clone(),
            };
        }
        if cur.pinned != snap.pinned {
            s.fields.pinned = Lww {
                v: cur.pinned,
                t: t.clone(),
            };
        }
        if cur.trashed != snap.trashed {
            s.fields.deleted = Lww {
                v: if cur.trashed {
                    Some("trash".into())
                } else {
                    None
                },
                t: t.clone(),
            };
        }
        if cur.tags != snap.tags {
            s.fields.tags = Lww {
                v: ln.tag_names.clone(),
                t: t.clone(),
            };
        }
        if cur.cipher != snap.cipher {
            s.fields.cipher = Lww {
                v: cur.cipher.clone(),
                t: t.clone(),
            };
        }
        if cur.attachments != snap.attachments {
            for (aid, rec) in &ln.atts {
                if !snap.attachments.contains(aid) {
                    s.fields
                        .attachments
                        .entry(aid.clone())
                        .or_insert_with(|| rec.clone());
                }
            }
            for aid in &snap.attachments {
                if !ln.atts.contains_key(aid) {
                    if let Some(r) = s.fields.attachments.get_mut(aid) {
                        r.deleted = true;
                    }
                }
            }
        }
        if let Some(body) = &cur.body {
            let base = snap.body.clone().unwrap_or_else(|| s.text.clone());
            if *body != base {
                // Merge with anything that arrived from the folder in the meantime.
                let merged = if s.text == base {
                    body.clone()
                } else {
                    text::merge3(&base, body, &s.text)
                };
                s.set_text(&merged)?;
                s.fields.edited = t.clone();
            }
        }
        s.db = Some(cur.clone());
        s.dirty = true;
        s.changed = true;
        Ok(())
    }
}

fn valid_hash(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Copy an attachment file into the notebook folder's `files/` (once; the
/// name is its content hash, so every computer writes the same bytes).
fn upload_blob(blob_root: &Path, folder: &Path, hash: &str) -> Result<()> {
    if !valid_hash(hash) {
        return Ok(());
    }
    let dest = folder.join("files").join(hash);
    if dest.exists() {
        return Ok(());
    }
    let store = jotly_store::BlobStore::new(blob_root).map_err(err)?;
    let src = store.path_for(hash).map_err(err)?;
    if !src.exists() {
        return Ok(()); // not on this computer
    }
    let data = std::fs::read(&src).map_err(err)?;
    write_atomic(&dest, &data)
}

/// Make sure this computer's attachment store has `hash`, copying it from
/// the notebook folder. False while the file hasn't arrived (or is partial).
fn fetch_blob(blob_root: &Path, folder: &Path, hash: &str) -> bool {
    if !valid_hash(hash) {
        return false;
    }
    let Ok(store) = jotly_store::BlobStore::new(blob_root) else {
        return false;
    };
    if store.contains(hash) {
        return true;
    }
    let src = folder.join("files").join(hash);
    let Ok(data) = std::fs::read(&src) else {
        return false;
    };
    if blake3::hash(&data).to_hex().as_str() != hash {
        return false; // still downloading
    }
    store.put_bytes(&data).is_ok()
}

fn load_tag_ids(conn: &Connection) -> Result<HashMap<String, Uuid>> {
    let mut out = HashMap::new();
    let mut st = conn
        .prepare("SELECT id, name FROM tags WHERE deleted_at IS NULL")
        .map_err(err)?;
    let rows = st
        .query_map([], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(err)?;
    for r in rows {
        let (id, name) = r.map_err(err)?;
        if let Ok(id) = Uuid::from_slice(&id) {
            out.entry(name.to_lowercase()).or_insert(id);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
