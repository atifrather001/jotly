//! Automatic backup of the library to a folder that a cloud service syncs
//! (OneDrive, iCloud Drive, Google Drive, Dropbox, ...).
//!
//! The live database stays in the app data folder: syncing an open SQLite file
//! directly can corrupt it or produce conflict copies. Instead, Jotly writes
//! into `<folder>/Jotly Backup/`:
//!   - `jotly-library.db`  consistent snapshot (`VACUUM INTO`), restorable in Settings
//!   - `history/`          the last few dated snapshots
//!   - `Markdown/<Notebook>/<Title>.md`  readable copies of every unencrypted note
//!   - `library.salt` / `library.verify` so encrypted notes can be opened after a restore
//!   - `device.json`       which computer wrote the latest snapshot, and when
//!
//! Several computers can share one folder: a computer only overwrites the
//! snapshot if it wrote it last or has restored the newer one, so one
//! computer never silently replaces notes written on another.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CONFIG_FILE: &str = "cloud-backup.json";
const BACKUP_DIR: &str = "Jotly Backup";
const HISTORY_KEEP: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudBackupConfig {
    pub folder: Option<String>,
    #[serde(default = "default_interval")]
    pub interval_minutes: u64,
    #[serde(default = "default_true")]
    pub include_markdown: bool,
    #[serde(default)]
    pub last_run: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
    /// Library fingerprint at the last successful backup (skip unchanged runs).
    #[serde(default)]
    pub last_fingerprint: Option<String>,
    /// `at` of another computer's snapshot we restored (we're caught up with it).
    #[serde(default)]
    pub remote_seen: Option<String>,
}

/// Contents of `Jotly Backup/device.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceStamp {
    pub device_id: String,
    pub device_name: String,
    pub at: String,
}

/// Status of the backup folder as seen from this computer.
#[derive(Debug, Clone, Serialize)]
pub struct CloudStatus {
    /// Set when another computer wrote a snapshot this one hasn't restored.
    pub newer_from: Option<DeviceStamp>,
    pub this_device: String,
}

/// Error prefix the UI recognises to offer "Restore" or "Overwrite".
pub const OTHER_DEVICE_ERR: &str = "OTHER_DEVICE:";

/// Stable id for this computer's Jotly install (stored in the data folder).
pub fn device_id(data_dir: &Path) -> String {
    let p = data_dir.join("device-id");
    if let Ok(s) = std::fs::read_to_string(&p) {
        let s = s.trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    let id = uuid::Uuid::now_v7().to_string();
    let _ = std::fs::write(&p, &id);
    id
}

/// Human name of this computer (Windows COMPUTERNAME, macOS ComputerName, hostname).
pub fn device_name() -> String {
    if let Ok(n) = std::env::var("COMPUTERNAME") {
        if !n.trim().is_empty() {
            return n.trim().to_string();
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(o) = std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
    {
        let n = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if !n.is_empty() {
            return n;
        }
    }
    if let Ok(o) = std::process::Command::new("hostname").output() {
        let n = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if !n.is_empty() {
            return n;
        }
    }
    "This computer".into()
}

fn read_stamp(folder: &Path) -> Option<DeviceStamp> {
    let s = std::fs::read_to_string(folder.join(BACKUP_DIR).join("device.json")).ok()?;
    serde_json::from_str(&s).ok()
}

/// Another computer's snapshot that this one hasn't restored yet, if any.
fn foreign_newer(data_dir: &Path, cfg: &CloudBackupConfig) -> Option<DeviceStamp> {
    let folder = cfg.folder.as_deref().filter(|f| !f.trim().is_empty())?;
    let st = match read_stamp(Path::new(folder)) {
        Some(st) => st,
        None => {
            // Snapshot from an older Jotly (no device.json). Only ours if this
            // computer has backed up or restored with this folder before.
            let lib = Path::new(folder).join(BACKUP_DIR).join("jotly-library.db");
            if !lib.exists() || cfg.last_run.is_some() || cfg.remote_seen.is_some() {
                return None;
            }
            let at: chrono::DateTime<chrono::Utc> = std::fs::metadata(&lib)
                .and_then(|m| m.modified())
                .ok()?
                .into();
            DeviceStamp {
                device_id: String::new(),
                device_name: "Another computer".into(),
                at: at.to_rfc3339(),
            }
        }
    };
    if st.device_id == device_id(data_dir) || cfg.remote_seen.as_deref() == Some(st.at.as_str()) {
        return None;
    }
    Some(st)
}

pub fn status(data_dir: &Path) -> CloudStatus {
    let cfg = load_config(data_dir);
    CloudStatus {
        newer_from: foreign_newer(data_dir, &cfg),
        this_device: device_name(),
    }
}

fn default_interval() -> u64 {
    15
}
fn default_true() -> bool {
    true
}

impl Default for CloudBackupConfig {
    fn default() -> Self {
        Self {
            folder: None,
            interval_minutes: default_interval(),
            include_markdown: true,
            last_run: None,
            last_error: None,
            last_fingerprint: None,
            remote_seen: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CloudBackupResult {
    pub path: String,
    pub notes: usize,
    pub markdown_files: usize,
    pub at: String,
}

#[derive(Debug, Serialize)]
pub struct CloudFolder {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct CloudSnapshot {
    pub path: String,
    pub modified: String,
    pub size: u64,
}

static RUN_LOCK: Mutex<()> = Mutex::new(());

pub fn load_config(data_dir: &Path) -> CloudBackupConfig {
    std::fs::read_to_string(data_dir.join(CONFIG_FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(data_dir: &Path, cfg: &CloudBackupConfig) -> Result<(), String> {
    let s = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(data_dir.join(CONFIG_FILE), s).map_err(|e| e.to_string())
}

/// Well-known cloud sync folders that exist on this computer.
/// Button label for a detected folder. OneDrive work/school folders are named
/// "OneDrive - <Organization>", so show the organization to tell accounts apart.
fn folder_label(kind: &str, p: &Path) -> String {
    let leaf = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if kind.starts_with("OneDrive") {
        if let Some(org) = leaf.strip_prefix("OneDrive - ") {
            return format!("OneDrive ({org})");
        }
        if leaf == "OneDrive" || leaf == "OneDrive-Personal" {
            return "OneDrive (personal)".into();
        }
        // macOS: ~/Library/CloudStorage/OneDrive-<Organization>
        if let Some(org) = leaf.strip_prefix("OneDrive-") {
            return format!("OneDrive ({org})");
        }
    }
    // macOS: ~/Library/CloudStorage/GoogleDrive-<account>/My Drive
    if kind == "Google Drive" {
        let acct = if leaf == "My Drive" {
            p.parent()
                .and_then(|q| q.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            leaf.clone()
        };
        if let Some(a) = acct.strip_prefix("GoogleDrive-") {
            return format!("Google Drive ({a})");
        }
    }
    kind.to_string()
}

pub fn detect_folders() -> Vec<CloudFolder> {
    let mut out = Vec::new();
    let mut push = |name: &str, p: PathBuf| {
        let path = p.display().to_string();
        // Windows paths are case-insensitive and env vars may add a trailing slash.
        let key = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
        if p.is_dir() && !out.iter().any(|f: &CloudFolder| key(&f.path) == key(&path)) {
            out.push(CloudFolder {
                name: folder_label(name, &p),
                path,
            });
        }
    };
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    if let Some(od) = std::env::var_os("OneDrive") {
        push("OneDrive", PathBuf::from(od));
    }
    if let Some(od) = std::env::var_os("OneDriveConsumer") {
        push("OneDrive", PathBuf::from(od));
    }
    if let Some(od) = std::env::var_os("OneDriveCommercial") {
        push("OneDrive (work)", PathBuf::from(od));
    }
    if let Some(h) = &home {
        push("OneDrive", h.join("OneDrive"));
        push("Dropbox", h.join("Dropbox"));
        push("iCloud Drive", h.join("iCloudDrive"));
        push("Google Drive", h.join("Google Drive"));
        push("Google Drive", h.join("My Drive"));
        // macOS
        push(
            "iCloud Drive",
            h.join("Library/Mobile Documents/com~apple~CloudDocs"),
        );
        if let Ok(rd) = std::fs::read_dir(h.join("Library/CloudStorage")) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                let label = if n.starts_with("GoogleDrive") {
                    "Google Drive"
                } else if n.starts_with("OneDrive") {
                    "OneDrive"
                } else if n.starts_with("Dropbox") {
                    "Dropbox"
                } else {
                    "Cloud storage"
                };
                let p = e.path();
                // Google Drive for desktop puts files under "My Drive".
                if p.join("My Drive").is_dir() {
                    push(label, p.join("My Drive"));
                } else {
                    push(label, p);
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(h) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with("OneDrive - ") {
                    push("OneDrive (work)", e.path());
                }
                if n.starts_with("Dropbox (") {
                    push("Dropbox", e.path());
                }
            }
        }
    }
    // Google Drive for desktop on Windows mounts a drive letter (often G:).
    #[cfg(windows)]
    for letter in ['G', 'H', 'I', 'J'] {
        push(
            "Google Drive",
            PathBuf::from(format!("{letter}:\\My Drive")),
        );
    }
    out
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
        "Untitled".into()
    } else {
        t
    }
}

/// Fingerprint of the library contents, used to skip unchanged backups.
fn fingerprint(db: &Path) -> Option<String> {
    let conn = jotly_store::open(db).ok()?;
    conn.query_row(
        "SELECT COALESCE(MAX(updated),'') || ':' || COUNT(*) || ':' || COALESCE(SUM(deleted_at IS NOT NULL),0) || ':' ||
                (SELECT COUNT(*) FROM tags) || ':' || (SELECT COUNT(*) FROM note_tags) || ':' || (SELECT COUNT(*) FROM notebooks) FROM notes",
        [],
        |r| r.get::<_, String>(0),
    )
    .ok()
}

/// Write a backup now. `data_dir` is the app data folder containing jotly.db.
/// With `force = false`, refuses (OTHER_DEVICE_ERR) when another computer
/// wrote a newer snapshot this one hasn't restored.
pub fn run(data_dir: &Path, force: bool) -> Result<CloudBackupResult, String> {
    let _guard = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut cfg = load_config(data_dir);
    let folder = cfg
        .folder
        .clone()
        .filter(|f| !f.trim().is_empty())
        .ok_or("Choose a backup folder first")?;
    if !force {
        if let Some(st) = foreign_newer(data_dir, &cfg) {
            let msg = format!("{OTHER_DEVICE_ERR}{}|{}", st.device_name, st.at);
            cfg.last_error = Some(format!(
                "Not backed up: {} saved newer notes to this folder. Restore them first, or use Back up now to overwrite.",
                st.device_name
            ));
            let _ = save_config(data_dir, &cfg);
            return Err(msg);
        }
    }
    let fp = fingerprint(&data_dir.join("jotly.db"));
    let result = run_inner(data_dir, Path::new(&folder), cfg.include_markdown);
    match &result {
        Ok(r) => {
            cfg.last_run = Some(r.at.clone());
            cfg.last_error = None;
            cfg.last_fingerprint = fp;
            cfg.remote_seen = None;
            let stamp = DeviceStamp {
                device_id: device_id(data_dir),
                device_name: device_name(),
                at: r.at.clone(),
            };
            if let Ok(j) = serde_json::to_string_pretty(&stamp) {
                let _ = std::fs::write(Path::new(&folder).join(BACKUP_DIR).join("device.json"), j);
            }
        }
        Err(e) => cfg.last_error = Some(e.clone()),
    }
    let _ = save_config(data_dir, &cfg);
    result
}

fn run_inner(
    data_dir: &Path,
    folder: &Path,
    include_markdown: bool,
) -> Result<CloudBackupResult, String> {
    use jotly_store::{NoteRepo, NotebookRepo};
    if !folder.is_dir() {
        return Err(format!("Backup folder not found: {}", folder.display()));
    }
    let db = data_dir.join("jotly.db");
    let root = folder.join(BACKUP_DIR);
    let history = root.join("history");
    std::fs::create_dir_all(&history).map_err(|e| e.to_string())?;
    let conn = jotly_store::open(&db).map_err(|e| e.to_string())?;

    // 1. Consistent DB snapshot: VACUUM INTO a temp file, then rename over the old one.
    let tmp = root.join("jotly-library.db.tmp");
    let _ = std::fs::remove_file(&tmp);
    let tmp_sql = tmp.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{tmp_sql}'"))
        .map_err(|e| format!("snapshot failed: {e}"))?;
    let main = root.join("jotly-library.db");
    std::fs::rename(&tmp, &main)
        .or_else(|_| {
            std::fs::copy(&tmp, &main)
                .map(|_| ())
                .and_then(|_| std::fs::remove_file(&tmp))
        })
        .map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now();
    let dated = history.join(format!("jotly-{}.db", stamp.format("%Y-%m-%d-%H%M%S")));
    let _ = std::fs::copy(&main, &dated);
    prune_history(&history, HISTORY_KEEP);

    // 2. Passphrase salt + verifier (needed to open encrypted notes after a restore).
    for f in ["library.salt", "library.verify"] {
        let src = data_dir.join(f);
        if src.exists() {
            let _ = std::fs::copy(&src, root.join(f));
        }
    }

    // 3. Readable Markdown mirror.
    let notes: Vec<_> = NoteRepo::new(&conn).list().map_err(|e| e.to_string())?;
    let mut md_count = 0;
    if include_markdown {
        let md_root = root.join("Markdown");
        std::fs::create_dir_all(&md_root).map_err(|e| e.to_string())?;
        let nb_names: HashMap<_, _> = NotebookRepo::new(&conn)
            .list()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|n| (n.id, n.name))
            .collect();
        let tag_names = note_tag_names(&conn);
        let mut written: HashSet<PathBuf> = HashSet::new();
        for n in notes
            .iter()
            .filter(|n| !n.encrypted && n.deleted_at.is_none())
        {
            let nb = n
                .notebook_id
                .and_then(|id| nb_names.get(&id).cloned())
                .unwrap_or_else(|| "No notebook".into());
            let dir = md_root.join(safe_name(&nb));
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let base = safe_name(if n.title.trim().is_empty() {
                "Untitled"
            } else {
                &n.title
            });
            let mut path = dir.join(format!("{base}.md"));
            let mut k = 2;
            while written.contains(&path) {
                path = dir.join(format!("{base} ({k}).md"));
                k += 1;
            }
            let body = match jotly_export::note_html(n) {
                Some(html) => jotly_export::html_to_markdown(&html),
                None => n.body_text.clone(),
            };
            let tags = tag_names
                .get(&n.id.to_string())
                .cloned()
                .unwrap_or_default();
            let mut front = format!(
                "---\ntitle: \"{}\"\ncreated: {}\nupdated: {}\n",
                n.title.replace('"', "'"),
                n.created.to_rfc3339(),
                n.updated.to_rfc3339()
            );
            if !tags.is_empty() {
                front.push_str(&format!(
                    "tags: [{}]\n",
                    tags.iter()
                        .map(|t| format!("\"{}\"", t.replace('"', "'")))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            front.push_str("---\n\n");
            let content = format!("{front}# {}\n\n{}\n", n.title, body.trim());
            // Only rewrite changed files so the cloud client doesn't re-upload everything.
            if std::fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
                std::fs::write(&path, &content).map_err(|e| e.to_string())?;
            }
            written.insert(path);
            md_count += 1;
        }
        remove_stale(&md_root, &written);
    }

    Ok(CloudBackupResult {
        path: root.display().to_string(),
        notes: notes.len(),
        markdown_files: md_count,
        at: chrono::Utc::now().to_rfc3339(),
    })
}

fn note_tag_names(conn: &rusqlite::Connection) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    if let Ok(mut st) = conn.prepare("SELECT nt.note_id, t.name FROM note_tags nt JOIN tags t ON t.id = nt.tag_id ORDER BY t.name") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, uuid::Uuid>(0)?, r.get::<_, String>(1)?))) {
            for (id, name) in rows.flatten() {
                out.entry(id.to_string()).or_default().push(name);
            }
        }
    }
    out
}

/// Delete Markdown files (and empty notebook folders) for notes that no longer exist.
fn remove_stale(md_root: &Path, keep: &HashSet<PathBuf>) {
    let Ok(dirs) = std::fs::read_dir(md_root) else {
        return;
    };
    for d in dirs.flatten() {
        let p = d.path();
        if !p.is_dir() {
            continue;
        }
        if let Ok(files) = std::fs::read_dir(&p) {
            for f in files.flatten() {
                let fp = f.path();
                if fp.extension().map(|e| e == "md").unwrap_or(false) && !keep.contains(&fp) {
                    let _ = std::fs::remove_file(&fp);
                }
            }
        }
        let _ = std::fs::remove_dir(&p); // only succeeds when empty
    }
}

fn prune_history(dir: &Path, keep: usize) {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().map(|e| e == "db").unwrap_or(false))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    while files.len() > keep {
        let _ = std::fs::remove_file(files.remove(0));
    }
}

/// Snapshots available for restore in the configured folder (newest first).
pub fn list_snapshots(data_dir: &Path) -> Vec<CloudSnapshot> {
    let cfg = load_config(data_dir);
    let Some(folder) = cfg.folder else {
        return vec![];
    };
    let root = Path::new(&folder).join(BACKUP_DIR);
    // Every run writes the latest copy plus a dated copy in history/, so list
    // the history (newest first) and fall back to the latest copy alone.
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root.join("history")) {
        paths = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map(|e| e == "db").unwrap_or(false))
            .collect();
        paths.sort();
        paths.reverse();
    }
    if paths.is_empty() {
        paths.push(root.join("jotly-library.db"));
    }
    paths
        .into_iter()
        .filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?;
            let modified: chrono::DateTime<chrono::Local> = m.modified().ok()?.into();
            Some(CloudSnapshot {
                path: p.display().to_string(),
                modified: modified.to_rfc3339(),
                size: m.len(),
            })
        })
        .collect()
}

/// Replace the local library with a backup snapshot. The current library is
/// first saved to `backups/pre-restore-*.db` in the app data folder.
pub fn restore(data_dir: &Path, snapshot: &Path) -> Result<(), String> {
    let _guard = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    if !snapshot.is_file() {
        return Err("Backup file not found".into());
    }
    let mut cfg = load_config(data_dir);
    // Validate the snapshot is a Jotly database.
    {
        let c = rusqlite::Connection::open_with_flags(
            snapshot,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|e| e.to_string())?;
        c.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get::<_, i64>(0))
            .map_err(|_| "Not a Jotly library file".to_string())?;
    }
    let db = data_dir.join("jotly.db");
    let safety = data_dir.join("backups");
    std::fs::create_dir_all(&safety).map_err(|e| e.to_string())?;
    if db.exists() {
        let conn = jotly_store::open(&db).map_err(|e| e.to_string())?;
        let dest = safety.join(format!(
            "pre-restore-{}.db",
            chrono::Local::now().format("%Y-%m-%d-%H%M%S")
        ));
        let d = dest.to_string_lossy().replace('\'', "''");
        conn.execute_batch(&format!("VACUUM INTO '{d}'"))
            .map_err(|e| format!("could not save current library: {e}"))?;
        // Checkpoint so no WAL content is left that would be replayed onto the restored file.
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }
    let tmp = data_dir.join("jotly.db.restore");
    std::fs::copy(snapshot, &tmp).map_err(|e| e.to_string())?;
    for ext in ["jotly.db-wal", "jotly.db-shm"] {
        let _ = std::fs::remove_file(data_dir.join(ext));
    }
    std::fs::rename(&tmp, &db)
        .or_else(|_| {
            std::fs::copy(&tmp, &db)
                .map(|_| ())
                .and_then(|_| std::fs::remove_file(&tmp))
        })
        .map_err(|e| e.to_string())?;
    // Bring the passphrase files along if the backup has them and we have none.
    if let Some(root) = snapshot.parent().map(|p| {
        if p.ends_with("history") {
            p.parent().unwrap_or(p)
        } else {
            p
        }
    }) {
        for f in ["library.salt", "library.verify"] {
            let src = root.join(f);
            if src.exists() && !data_dir.join(f).exists() {
                let _ = std::fs::copy(&src, data_dir.join(f));
            }
        }
    }
    // We're now caught up with whatever computer wrote the folder's snapshot.
    if let Some(st) = cfg.folder.as_deref().and_then(|f| read_stamp(Path::new(f))) {
        cfg.remote_seen = Some(st.at);
    } else {
        cfg.remote_seen = Some("legacy".into());
    }
    cfg.last_fingerprint = fingerprint(&db);
    cfg.last_error = None;
    let _ = save_config(data_dir, &cfg);
    Ok(())
}

/// True when the local library has no notes but the backup folder already
/// holds a library, e.g. a fresh install pointed at an existing backup before
/// the user pressed Restore. Scheduled runs skip then; "Back up now" still works.
fn would_clobber_with_empty(data_dir: &Path, cfg: &CloudBackupConfig) -> bool {
    let Some(folder) = cfg.folder.as_deref() else {
        return false;
    };
    if !Path::new(folder)
        .join(BACKUP_DIR)
        .join("jotly-library.db")
        .exists()
    {
        return false;
    }
    let Ok(c) = rusqlite::Connection::open_with_flags(
        data_dir.join("jotly.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) else {
        return false;
    };
    c.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get::<_, i64>(0))
        .map(|n| n == 0)
        .unwrap_or(false)
}

/// True when an automatic backup should run now.
fn due(cfg: &CloudBackupConfig, fp: &Option<String>) -> bool {
    if cfg
        .folder
        .as_deref()
        .map(|f| f.trim().is_empty())
        .unwrap_or(true)
        || cfg.interval_minutes == 0
    {
        return false;
    }
    if fp.is_none() || *fp == cfg.last_fingerprint {
        return false; // nothing changed since the last backup
    }
    match cfg
        .last_run
        .as_deref()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
    {
        Some(t) => {
            (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_seconds()
                >= (cfg.interval_minutes * 60) as i64
        }
        None => true,
    }
}

/// Back up once if anything changed since the last backup (used when the app
/// quits, so long intervals never lose a session's notes).
pub fn backup_if_changed(data_dir: &Path) {
    let cfg = load_config(data_dir);
    if cfg
        .folder
        .as_deref()
        .map(|f| f.trim().is_empty())
        .unwrap_or(true)
        || cfg.interval_minutes == 0
    {
        return;
    }
    let fp = fingerprint(&data_dir.join("jotly.db"));
    if fp.is_some() && fp != cfg.last_fingerprint && !would_clobber_with_empty(data_dir, &cfg) {
        match run(data_dir, false) {
            Ok(r) => tracing::info!("cloud backup on exit: {} notes", r.notes),
            Err(e) => tracing::warn!("cloud backup on exit skipped: {e}"),
        }
    }
}

/// Background scheduler: backs up every `interval_minutes` (measured from the
/// last backup, across restarts) when something changed.
pub fn spawn(data_dir: PathBuf) {
    std::thread::Builder::new()
        .name("jotly-cloud-backup".into())
        .spawn(move || {
            // First check shortly after start, then once a minute.
            std::thread::sleep(Duration::from_secs(20));
            let mut last_attempt: Option<Instant> = None;
            loop {
                let cfg = load_config(&data_dir);
                let fp = fingerprint(&data_dir.join("jotly.db"));
                // After a refused run (another computer), retry at most every 10 minutes.
                let cooled = last_attempt
                    .map(|t| t.elapsed() >= Duration::from_secs(600))
                    .unwrap_or(true);
                if cooled && due(&cfg, &fp) && !would_clobber_with_empty(&data_dir, &cfg) {
                    last_attempt = Some(Instant::now());
                    match run(&data_dir, false) {
                        Ok(r) => {
                            tracing::info!("cloud backup written to {} ({} notes)", r.path, r.notes)
                        }
                        Err(e) => tracing::warn!("cloud backup failed: {e}"),
                    }
                }
                std::thread::sleep(Duration::from_secs(60));
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    #[test]
    fn onedrive_labels_show_account() {
        use std::path::Path;
        assert_eq!(
            super::folder_label(
                "OneDrive",
                Path::new("C:/Users/a/OneDrive - NexaSecure Cloud & AI")
            ),
            "OneDrive (NexaSecure Cloud & AI)"
        );
        assert_eq!(
            super::folder_label("OneDrive (work)", Path::new("C:/Users/a/OneDrive")),
            "OneDrive (personal)"
        );
        assert_eq!(
            super::folder_label("Dropbox", Path::new("C:/Users/a/Dropbox")),
            "Dropbox"
        );
        assert_eq!(
            super::folder_label(
                "OneDrive",
                Path::new("/Users/a/Library/CloudStorage/OneDrive-NexaSecure")
            ),
            "OneDrive (NexaSecure)"
        );
        assert_eq!(
            super::folder_label(
                "OneDrive",
                Path::new("/Users/a/Library/CloudStorage/OneDrive-Personal")
            ),
            "OneDrive (personal)"
        );
        assert_eq!(
            super::folder_label(
                "Google Drive",
                Path::new("/Users/a/Library/CloudStorage/GoogleDrive-a@b.com/My Drive")
            ),
            "Google Drive (a@b.com)"
        );
    }

    use super::*;

    #[test]
    fn backup_and_restore_round_trip() {
        let tmp = std::env::temp_dir().join(format!("jotly-cloud-{}", uuid::Uuid::now_v7()));
        let data = tmp.join("data");
        let cloud = tmp.join("OneDrive");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&cloud).unwrap();
        let db = data.join("jotly.db");
        {
            let conn = jotly_store::open(&db).unwrap();
            let now = chrono::Utc::now();
            let note = jotly_core::Note {
                id: uuid::Uuid::now_v7(),
                notebook_id: None,
                title: "Groceries".into(),
                body_ydoc: b"<p>Milk and <strong>eggs</strong></p>".to_vec(),
                body_text: "Milk and eggs".into(),
                created: now,
                updated: now,
                pinned: false,
                encrypted: false,
                source_url: None,
                location: None,
                deleted_at: None,
            };
            jotly_store::NoteRepo::new(&conn).insert(&note).unwrap();
        }
        let cfg = CloudBackupConfig {
            folder: Some(cloud.display().to_string()),
            ..Default::default()
        };
        save_config(&data, &cfg).unwrap();
        let r = run(&data, false).unwrap();
        assert_eq!(r.notes, 1);
        assert_eq!(r.markdown_files, 1);
        let md =
            std::fs::read_to_string(cloud.join("Jotly Backup/Markdown/No notebook/Groceries.md"))
                .unwrap();
        assert!(md.contains("# Groceries"));
        assert!(md.contains("**eggs**"));
        assert!(load_config(&data).last_run.is_some());

        let snaps = list_snapshots(&data);
        assert!(!snaps.is_empty());
        // Wipe the library, then restore.
        {
            let conn = jotly_store::open(&db).unwrap();
            conn.execute("DELETE FROM notes", []).unwrap();
        }
        restore(&data, Path::new(&snaps[0].path)).unwrap();
        let conn = jotly_store::open(&db).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn second_computer_cannot_overwrite_until_it_restores() {
        let tmp = std::env::temp_dir().join(format!("jotly-cloud2-{}", uuid::Uuid::now_v7()));
        let (a, b, cloud) = (tmp.join("pc-a"), tmp.join("pc-b"), tmp.join("OneDrive"));
        for d in [&a, &b, &cloud] {
            std::fs::create_dir_all(d).unwrap();
        }
        for (dir, title) in [(&a, "From A"), (&b, "From B")] {
            let conn = jotly_store::open(dir.join("jotly.db")).unwrap();
            let now = chrono::Utc::now();
            let note = jotly_core::Note {
                id: uuid::Uuid::now_v7(),
                notebook_id: None,
                title: title.into(),
                body_ydoc: b"<p>x</p>".to_vec(),
                body_text: "x".into(),
                created: now,
                updated: now,
                pinned: false,
                encrypted: false,
                source_url: None,
                location: None,
                deleted_at: None,
            };
            jotly_store::NoteRepo::new(&conn).insert(&note).unwrap();
            let cfg = CloudBackupConfig {
                folder: Some(cloud.display().to_string()),
                ..Default::default()
            };
            save_config(dir, &cfg).unwrap();
        }
        run(&a, false).unwrap();
        // B has never restored A's snapshot: refused, A's notes are safe.
        let err = run(&b, false).unwrap_err();
        assert!(err.starts_with(OTHER_DEVICE_ERR));
        assert!(status(&b).newer_from.is_some());
        assert!(status(&a).newer_from.is_none());
        // After restoring, B may back up; then A is the one that's behind.
        restore(&b, &cloud.join("Jotly Backup/jotly-library.db")).unwrap();
        assert!(status(&b).newer_from.is_none());
        run(&b, false).unwrap();
        assert!(run(&a, false).unwrap_err().starts_with(OTHER_DEVICE_ERR));
        // Forcing overwrites.
        run(&a, true).unwrap();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
