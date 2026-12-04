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
}

fn default_interval() -> u64 {
    15
}
fn default_true() -> bool {
    true
}

impl Default for CloudBackupConfig {
    fn default() -> Self {
        Self { folder: None, interval_minutes: default_interval(), include_markdown: true, last_run: None, last_error: None }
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
    let leaf = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if kind.starts_with("OneDrive") {
        if let Some(org) = leaf.strip_prefix("OneDrive - ") {
            return format!("OneDrive ({org})");
        }
        if leaf == "OneDrive" {
            return "OneDrive (personal)".into();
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
            out.push(CloudFolder { name: folder_label(name, &p), path });
        }
    };
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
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
        push("iCloud Drive", h.join("Library/Mobile Documents/com~apple~CloudDocs"));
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
        push("Google Drive", PathBuf::from(format!("{letter}:\\My Drive")));
    }
    out
}

fn safe_name(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_.,()&'".contains(c) { c } else { '_' })
        .collect();
    let t = cleaned.trim().trim_matches('.').trim().to_string();
    let t: String = t.chars().take(80).collect();
    if t.is_empty() { "Untitled".into() } else { t }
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
pub fn run(data_dir: &Path) -> Result<CloudBackupResult, String> {
    let _guard = RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut cfg = load_config(data_dir);
    let folder = cfg.folder.clone().filter(|f| !f.trim().is_empty()).ok_or("Choose a backup folder first")?;
    let result = run_inner(data_dir, Path::new(&folder), cfg.include_markdown);
    match &result {
        Ok(r) => {
            cfg.last_run = Some(r.at.clone());
            cfg.last_error = None;
        }
        Err(e) => cfg.last_error = Some(e.clone()),
    }
    let _ = save_config(data_dir, &cfg);
    result
}

fn run_inner(data_dir: &Path, folder: &Path, include_markdown: bool) -> Result<CloudBackupResult, String> {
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
    conn.execute_batch(&format!("VACUUM INTO '{tmp_sql}'")).map_err(|e| format!("snapshot failed: {e}"))?;
    let main = root.join("jotly-library.db");
    std::fs::rename(&tmp, &main).or_else(|_| {
        std::fs::copy(&tmp, &main).map(|_| ()).and_then(|_| std::fs::remove_file(&tmp))
    }).map_err(|e| e.to_string())?;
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
        for n in notes.iter().filter(|n| !n.encrypted && n.deleted_at.is_none()) {
            let nb = n.notebook_id.and_then(|id| nb_names.get(&id).cloned()).unwrap_or_else(|| "No notebook".into());
            let dir = md_root.join(safe_name(&nb));
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let base = safe_name(if n.title.trim().is_empty() { "Untitled" } else { &n.title });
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
            let tags = tag_names.get(&n.id.to_string()).cloned().unwrap_or_default();
            let mut front = format!(
                "---\ntitle: \"{}\"\ncreated: {}\nupdated: {}\n",
                n.title.replace('"', "'"),
                n.created.to_rfc3339(),
                n.updated.to_rfc3339()
            );
            if !tags.is_empty() {
                front.push_str(&format!("tags: [{}]\n", tags.iter().map(|t| format!("\"{}\"", t.replace('"', "'"))).collect::<Vec<_>>().join(", ")));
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
    let Ok(dirs) = std::fs::read_dir(md_root) else { return };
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
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "db").unwrap_or(false)).collect())
        .unwrap_or_default();
    files.sort();
    while files.len() > keep {
        let _ = std::fs::remove_file(files.remove(0));
    }
}

/// Snapshots available for restore in the configured folder (newest first).
pub fn list_snapshots(data_dir: &Path) -> Vec<CloudSnapshot> {
    let cfg = load_config(data_dir);
    let Some(folder) = cfg.folder else { return vec![] };
    let root = Path::new(&folder).join(BACKUP_DIR);
    // Every run writes the latest copy plus a dated copy in history/, so list
    // the history (newest first) and fall back to the latest copy alone.
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root.join("history")) {
        paths = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "db").unwrap_or(false)).collect();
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
            Some(CloudSnapshot { path: p.display().to_string(), modified: modified.to_rfc3339(), size: m.len() })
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
    // Validate the snapshot is a Jotly database.
    {
        let c = rusqlite::Connection::open_with_flags(snapshot, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        c.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get::<_, i64>(0)).map_err(|_| "Not a Jotly library file".to_string())?;
    }
    let db = data_dir.join("jotly.db");
    let safety = data_dir.join("backups");
    std::fs::create_dir_all(&safety).map_err(|e| e.to_string())?;
    if db.exists() {
        let conn = jotly_store::open(&db).map_err(|e| e.to_string())?;
        let dest = safety.join(format!("pre-restore-{}.db", chrono::Local::now().format("%Y-%m-%d-%H%M%S")));
        let d = dest.to_string_lossy().replace('\'', "''");
        conn.execute_batch(&format!("VACUUM INTO '{d}'")).map_err(|e| format!("could not save current library: {e}"))?;
        // Checkpoint so no WAL content is left that would be replayed onto the restored file.
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }
    let tmp = data_dir.join("jotly.db.restore");
    std::fs::copy(snapshot, &tmp).map_err(|e| e.to_string())?;
    for ext in ["jotly.db-wal", "jotly.db-shm"] {
        let _ = std::fs::remove_file(data_dir.join(ext));
    }
    std::fs::rename(&tmp, &db).or_else(|_| std::fs::copy(&tmp, &db).map(|_| ()).and_then(|_| std::fs::remove_file(&tmp))).map_err(|e| e.to_string())?;
    // Bring the passphrase files along if the backup has them and we have none.
    if let Some(root) = snapshot.parent().map(|p| if p.ends_with("history") { p.parent().unwrap_or(p) } else { p }) {
        for f in ["library.salt", "library.verify"] {
            let src = root.join(f);
            if src.exists() && !data_dir.join(f).exists() {
                let _ = std::fs::copy(&src, data_dir.join(f));
            }
        }
    }
    Ok(())
}

/// True when the local library has no notes but the backup folder already
/// holds a library, e.g. a fresh install pointed at an existing backup before
/// the user pressed Restore. Scheduled runs skip then; "Back up now" still works.
fn would_clobber_with_empty(data_dir: &Path, cfg: &CloudBackupConfig) -> bool {
    let Some(folder) = cfg.folder.as_deref() else { return false };
    if !Path::new(folder).join(BACKUP_DIR).join("jotly-library.db").exists() {
        return false;
    }
    let Ok(c) = rusqlite::Connection::open_with_flags(data_dir.join("jotly.db"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else { return false };
    c.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get::<_, i64>(0)).map(|n| n == 0).unwrap_or(false)
}

/// Background scheduler: backs up every `interval_minutes` when something changed.
pub fn spawn(data_dir: PathBuf) {
    std::thread::Builder::new()
        .name("jotly-cloud-backup".into())
        .spawn(move || {
            let mut last_fp: Option<String> = None;
            let mut last_run: Option<Instant> = None;
            // First check shortly after start, then once a minute.
            std::thread::sleep(Duration::from_secs(20));
            loop {
                let cfg = load_config(&data_dir);
                if cfg.folder.as_deref().map(|f| !f.trim().is_empty()).unwrap_or(false) && cfg.interval_minutes > 0 {
                    let due = last_run.map(|t| t.elapsed() >= Duration::from_secs(cfg.interval_minutes * 60)).unwrap_or(true);
                    if due {
                        let fp = fingerprint(&data_dir.join("jotly.db"));
                        if fp.is_some() && fp != last_fp && !would_clobber_with_empty(&data_dir, &cfg) {
                            match run(&data_dir) {
                                Ok(r) => tracing::info!("cloud backup written to {} ({} notes)", r.path, r.notes),
                                Err(e) => tracing::warn!("cloud backup failed: {e}"),
                            }
                            last_fp = fp;
                        }
                        last_run = Some(Instant::now());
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
        assert_eq!(super::folder_label("OneDrive", Path::new("C:/Users/a/OneDrive - NexaSecure Cloud & AI")), "OneDrive (NexaSecure Cloud & AI)");
        assert_eq!(super::folder_label("OneDrive (work)", Path::new("C:/Users/a/OneDrive")), "OneDrive (personal)");
        assert_eq!(super::folder_label("Dropbox", Path::new("C:/Users/a/Dropbox")), "Dropbox");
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
        let cfg = CloudBackupConfig { folder: Some(cloud.display().to_string()), ..Default::default() };
        save_config(&data, &cfg).unwrap();
        let r = run(&data).unwrap();
        assert_eq!(r.notes, 1);
        assert_eq!(r.markdown_files, 1);
        let md = std::fs::read_to_string(cloud.join("Jotly Backup/Markdown/No notebook/Groceries.md")).unwrap();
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
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
