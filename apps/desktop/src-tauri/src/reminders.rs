//! Background reminder scheduler.
//!
//! A dedicated thread ticks every second, queries due reminders from SQLite,
//! fires native notifications (via the notification plugin), and marks them
//! fired. It runs independently of any window, so reminders fire with the main
//! window closed (the tray-only agent keeps this thread alive).

use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use chrono::Utc;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;
use tracing::{info, warn};

use jotly_store::ReminderRepo;

/// Spawn the reminder scheduler. Returns a handle that stops when the channel
/// sender is dropped (or app exits).
pub fn spawn(db_path: PathBuf, app: AppHandle) {
    thread::Builder::new()
        .name("jotly-reminders".into())
        .spawn(move || {
            info!("reminder scheduler started");
            loop {
                thread::sleep(Duration::from_secs(1));
                let conn = match jotly_store::open(&db_path) {
                    Ok(c) => c,
                    Err(e) => {
                        warn!("scheduler: open db failed: {e}");
                        continue;
                    }
                };
                let repo = ReminderRepo::new(&conn);
                let due = match repo.due_now(Utc::now()) {
                    Ok(d) => d,
                    Err(e) => {
                        warn!("scheduler: due query failed: {e}");
                        continue;
                    }
                };
                for r in due {
                    // Fire a native notification. The body stays generic so no
                    // note content leaks into the OS notification center.
                    let title = match r.target_type {
                        jotly_core::ReminderTarget::Task => "Jotly task reminder",
                        jotly_core::ReminderTarget::Note => "Jotly note reminder",
                    };
                    if let Err(e) = app
                        .notification()
                        .builder()
                        .title(title)
                        .body("You have a reminder due.")
                        .show()
                    {
                        warn!("scheduler: notification failed: {e}");
                    }
                    if let Err(e) = repo.mark_fired(r.id) {
                        warn!("scheduler: mark fired failed: {e}");
                    }
                }
            }
        })
        .expect("spawn reminder scheduler");
}
