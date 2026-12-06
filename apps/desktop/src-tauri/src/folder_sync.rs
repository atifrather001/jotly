//! Shared notebooks: live sync through a cloud-synced folder.
//!
//! The engine lives in `jotly-folder-sync`. This module runs it on a
//! background thread (every 2 seconds, and right after each change made in
//! the app) and tells the window when another computer's changes arrived.

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use jotly_folder_sync::{Discovery, Engine, LinkStatus, SyncReport};
use serde::Serialize;
use tauri::Emitter;

/// Event sent to the window after a sync pass changed the library.
pub const EVENT: &str = "folder-sync://changed";
const INTERVAL: Duration = Duration::from_secs(2);
/// How long "Open a shared notebook" searches the cloud folders.
const DISCOVER_BUDGET: Duration = Duration::from_secs(12);

static ENGINE: OnceLock<Mutex<Engine>> = OnceLock::new();
static KICK: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

/// Run a sync pass soon (call after changing notes or notebooks).
pub fn kick() {
    let (m, cv) = &KICK;
    *m.lock().unwrap_or_else(|p| p.into_inner()) = true;
    cv.notify_one();
}

/// Kicks a sync pass when dropped, i.e. after the command that holds it returns.
pub struct KickOnDrop;
impl Drop for KickOnDrop {
    fn drop(&mut self) {
        kick();
    }
}

pub fn init(data_dir: &Path, db_path: &Path) -> Result<(), String> {
    let id = crate::cloud_backup::device_id(data_dir);
    // Same attachment store as the commands and the clipper use.
    let blobs = data_dir.join("blobs-root");
    let engine = Engine::open(
        data_dir,
        db_path,
        &blobs,
        &id,
        &crate::cloud_backup::device_name(),
    )?;
    let _ = ENGINE.set(Mutex::new(engine));
    Ok(())
}

/// Run file work off the main thread. Synchronous Tauri commands run on the
/// main (UI) thread, and on macOS touching cloud folders can block for a long
/// time: File Provider (OneDrive, Google Drive, Dropbox in ~/Library/CloudStorage)
/// and iCloud may fetch from the network or wait on a privacy prompt. Doing
/// that on the main thread froze the whole window.
pub async fn off_main<R: Send + 'static>(
    f: impl FnOnce() -> Result<R, String> + Send + 'static,
) -> Result<R, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

fn with<R>(f: impl FnOnce(&mut Engine) -> Result<R, String>) -> Result<R, String> {
    let m = ENGINE.get().ok_or("Shared notebooks are not available")?;
    let mut e = m.lock().unwrap_or_else(|p| p.into_inner());
    f(&mut e)
}

fn tick(app: &tauri::AppHandle, local_changed: bool) -> SyncReport {
    let report = with(|e| Ok(e.tick(local_changed))).unwrap_or_default();
    if !report.is_empty() {
        let _ = app.emit(EVENT, &report);
    }
    report
}

/// Background loop.
pub fn spawn(app: tauri::AppHandle) {
    std::thread::Builder::new()
        .name("jotly-folder-sync".into())
        .spawn(move || loop {
            let local = {
                let (m, cv) = &KICK;
                let guard = m.lock().unwrap_or_else(|p| p.into_inner());
                let (mut g, _) = cv
                    .wait_timeout_while(guard, INTERVAL, |k| !*k)
                    .unwrap_or_else(|p| p.into_inner());
                std::mem::replace(&mut *g, false)
            };
            tick(&app, local);
        })
        .ok();
}

/// Replace the library file (a restore) with sync paused, then let the
/// engine know, so restored older notes are not sent out as new edits.
pub fn replacing_library<R>(f: impl FnOnce() -> Result<R, String>) -> Result<R, String> {
    let Some(m) = ENGINE.get() else { return f() };
    let mut e = m.lock().unwrap_or_else(|p| p.into_inner());
    let r = f()?;
    e.library_replaced();
    drop(e);
    kick();
    Ok(r)
}

/// Sync once more before the app quits, so the last edit reaches the folder.
pub fn flush() {
    let _ = with(|e| Ok(e.tick(true)));
}

// ── Commands ──────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn folder_sync_status() -> Result<Vec<LinkStatus>, String> {
    // The background sync pass holds the engine while it reads the cloud folder.
    off_main(|| with(|e| Ok(e.status()))).await
}

#[derive(Serialize)]
pub struct Shared {
    pub notebook_id: String,
    pub name: String,
    pub folder: String,
}

/// Share a notebook into `<folder>/Jotly/<notebook name>`.
#[tauri::command]
pub async fn folder_sync_share(
    app: tauri::AppHandle,
    notebook_id: String,
    folder: String,
) -> Result<Shared, String> {
    off_main(move || share_blocking(&app, notebook_id, folder)).await
}

fn share_blocking(
    app: &tauri::AppHandle,
    notebook_id: String,
    folder: String,
) -> Result<Shared, String> {
    let id = uuid::Uuid::parse_str(&notebook_id).map_err(|e| e.to_string())?;
    let dir = with(|e| e.link_new(id, Path::new(folder.trim())))?;
    tick(app, true);
    let name = with(|e| {
        Ok(e.status()
            .into_iter()
            .find(|s| s.notebook_id == notebook_id)
            .map(|s| s.notebook_name)
            .unwrap_or_default())
    })?;
    Ok(Shared {
        notebook_id,
        name,
        folder: dir.display().to_string(),
    })
}

/// Open a shared notebook folder on this computer.
#[tauri::command]
pub async fn folder_sync_open(app: tauri::AppHandle, folder: String) -> Result<Shared, String> {
    off_main(move || {
        let (id, name) = with(|e| e.join(Path::new(folder.trim())))?;
        tick(&app, true);
        Ok(Shared {
            notebook_id: id.to_string(),
            name,
            folder,
        })
    })
    .await
}

#[tauri::command]
pub async fn folder_sync_stop(notebook_id: String) -> Result<(), String> {
    let id = uuid::Uuid::parse_str(&notebook_id).map_err(|e| e.to_string())?;
    off_main(move || with(|e| e.unlink(id))).await
}

/// Shared notebooks in this computer's cloud folders (plus `extra`, a folder
/// the user typed), and which folders were searched.
#[tauri::command]
pub async fn folder_sync_discover(extra: Option<String>) -> Result<Discovery, String> {
    off_main(move || discover_blocking(extra)).await
}

fn discover_blocking(extra: Option<String>) -> Result<Discovery, String> {
    // Not holding the engine while searching: a slow cloud folder would
    // otherwise also hold up "Open folder" and the sync loop.
    let linked = with(|e| Ok(e.linked_notebooks()))?;
    let mut roots: Vec<(String, PathBuf)> = Vec::new();
    if let Some(x) = extra.filter(|x| !x.trim().is_empty()) {
        roots.push(("Typed folder".into(), jotly_folder_sync::clean_path(&x)));
    }
    let out = std::sync::Arc::new(Mutex::new(Discovery::default()));
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let worker_out = out.clone();
    // On macOS a single folder listing in ~/Library/CloudStorage can block
    // for minutes while OneDrive or Google Drive fetches it, and it can't be
    // interrupted. Search on a thread and answer with what was found when
    // time is up; the thread finishes on its own.
    std::thread::Builder::new()
        .name("jotly-discover".into())
        .spawn(move || {
            roots.extend(
                crate::cloud_backup::detect_folders()
                    .into_iter()
                    .map(|f| (f.name, PathBuf::from(f.path))),
            );
            let deadline = std::time::Instant::now() + DISCOVER_BUDGET;
            jotly_folder_sync::discover_into(&roots, &linked, deadline, &worker_out);
            let _ = done_tx.send(());
        })
        .map_err(|e| e.to_string())?;
    let finished = done_rx
        .recv_timeout(DISCOVER_BUDGET + Duration::from_secs(3))
        .is_ok();
    let mut d = out.lock().unwrap_or_else(|p| p.into_inner()).clone();
    if !finished {
        d.incomplete = true;
    }
    Ok(d)
}

#[tauri::command]
pub async fn folder_sync_now(app: tauri::AppHandle) -> Result<SyncReport, String> {
    off_main(move || Ok(tick(&app, true))).await
}
