#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager};
use tracing::info;

mod app_state;
mod clipper;
mod cloud_backup;
mod commands;
mod folder_sync;
mod mcp;
mod reminders;

use app_state::AppState;

fn main() {
    // `Jotly --mcp`: run as Claude Desktop's connector (no window).
    if mcp::wants_mcp() {
        std::process::exit(mcp::run());
    }
    let builder = tauri::Builder::<tauri::Wry>::default();
    // macOS only: Windows and Linux keep their windows free of a menu bar.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(app_menu);
    builder
        .plugin(tauri_plugin_log::Builder::default().build())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .on_menu_event(|app, event| {
            if event.id().as_ref() == "about" {
                // Show Jotly's own About window instead of the plain macOS panel.
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
                let _ = app.emit("open-about", ());
            }
        })
        .setup(|app| {
            info!("Jotly desktop starting");
            let state = AppState::new()?;
            let data_dir = app.path().app_data_dir()?;
            state.init_db_path(data_dir.as_path())?;

            // Seed schema and built-in templates early.
            let db_path = data_dir.join("jotly.db");
            if let Ok(conn) = jotly_store::open(&db_path) {
                let _ = jotly_store::TemplateRepo::new(&conn).seed_builtins();
            }

            // Reminder scheduler (fires with the main window closed).
            reminders::spawn(db_path.clone(), app.handle().clone());

            // Automatic backup to a cloud-synced folder (OneDrive, iCloud, Drive, Dropbox).
            cloud_backup::spawn(data_dir.clone());

            // Shared notebooks: live sync through a cloud-synced folder.
            match folder_sync::init(&data_dir, &db_path) {
                Ok(()) => folder_sync::spawn(app.handle().clone()),
                Err(e) => tracing::warn!("shared notebooks unavailable: {e}"),
            }

            // Loopback web-clipper channel (127.0.0.1). The port and token are
            // kept between launches so a paired extension keeps working.
            let mut clip_cfg = clipper::load_config(&data_dir);
            match clipper::start(
                db_path.clone(),
                data_dir.join("blobs-root"),
                clip_cfg.token.clone(),
                clip_cfg.port,
                Some({
                    // Show notes saved by Claude or the clipper straight away.
                    let handle = app.handle().clone();
                    std::sync::Arc::new(move || {
                        let _ = handle.emit("notes-changed", ());
                    })
                }),
            ) {
                Ok(srv) => {
                    clip_cfg.port = srv.addr.port();
                    if let Err(e) = clipper::save_config(&data_dir, &clip_cfg) {
                        tracing::warn!("could not save web clipper settings: {e}");
                    }
                    state.set_clipper(srv.addr.port(), clip_cfg.token);
                    info!("web clipper loopback on 127.0.0.1:{}", srv.addr.port());
                }
                Err(e) => tracing::warn!("web clipper failed to start: {e}"),
            }

            state.load_ai_settings();
            app.manage(state);

            // Open wide enough for the three panes and a one-line tag row:
            // about 90% of the screen, up to 1680x1050, centred.
            if let Some(win) = app.get_webview_window("main") {
                if let Ok(Some(mon)) = win.current_monitor() {
                    let scale = mon.scale_factor();
                    let size = mon.size().to_logical::<f64>(scale);
                    let w = (size.width * 0.9).clamp(900.0, 1680.0);
                    let h = (size.height * 0.88).clamp(600.0, 1050.0);
                    let _ = win.set_size(tauri::LogicalSize::new(w, h));
                    let _ = win.center();
                }
            }

            // System tray / menu-bar agent.
            let new_note = MenuItem::with_id(app, "new_note", "New note", true, None::<&str>)?;
            let new_task = MenuItem::with_id(app, "new_task", "New task", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit Jotly", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&new_note, &new_task, &quit])?;

            let _tray = TrayIconBuilder::with_id("jotly-tray")
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "quit" => app.exit(0),
                    _ => {
                        // Show the main window for other actions.
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health,
            // notebooks
            commands::create_notebook,
            commands::list_notebooks,
            commands::update_notebook,
            commands::delete_notebook,
            commands::restore_notebook,
            // tags
            commands::create_tag,
            commands::list_tags,
            commands::update_tag,
            commands::delete_tag,
            commands::restore_tag,
            // notes
            commands::create_note,
            commands::list_notes,
            commands::list_trashed_notes,
            commands::get_note,
            commands::update_note,
            commands::soft_delete_note,
            commands::restore_note,
            commands::move_note,
            commands::set_note_tags,
            commands::search_notes,
            commands::get_note_tags,
            commands::get_note_backlinks,
            commands::get_note_content,
            commands::purge_note,
            commands::empty_trash,
            commands::list_note_tag_pairs,
            commands::export_note_cmd,
            commands::export_library_cmd,
            // saved searches / structured search
            commands::list_saved_searches,
            commands::create_saved_search,
            commands::delete_saved_search,
            commands::search_with_filters,
            // attachments / ocr / pdf
            commands::add_attachment,
            commands::list_attachments,
            commands::extract_pdf_text_cmd,
            commands::run_pending_ocr,
            commands::search_attachment_text,
            commands::library_size,
            // tasks
            commands::create_task,
            commands::list_tasks,
            commands::list_tasks_bucket,
            commands::toggle_task,
            commands::delete_task,
            // reminders
            commands::create_reminder,
            commands::list_reminders,
            commands::due_reminders,
            commands::mark_reminder_fired,
            // templates
            commands::list_templates,
            commands::save_note_as_template,
            commands::render_template,
            commands::delete_template,
            // links
            commands::sync_note_links,
            // version history
            commands::list_note_versions,
            commands::snapshot_note,
            commands::restore_note_version,
            // import / export
            commands::import_enex_cmd,
            commands::export_note_markdown_cmd,
            commands::export_json_backup_cmd,
            // backups
            commands::create_backup_cmd,
            commands::list_backups_cmd,
            commands::logical_db_hash,
            // security / encryption
            commands::unlock_library,
            commands::lock_library,
            commands::is_locked,
            commands::set_app_lock,
            commands::app_info,
            commands::open_project_url,
            commands::open_external_url,
            commands::third_party_licenses,
            commands::get_cloud_backup,
            commands::set_cloud_backup,
            commands::run_cloud_backup,
            commands::detect_cloud_folders,
            commands::list_cloud_snapshots,
            commands::restore_cloud_snapshot,
            commands::cloud_backup_status,
            folder_sync::folder_sync_status,
            folder_sync::folder_sync_share,
            folder_sync::folder_sync_open,
            folder_sync::folder_sync_stop,
            folder_sync::folder_sync_discover,
            folder_sync::folder_sync_now,
            commands::touch_activity,
            commands::check_auto_lock,
            commands::set_auto_lock,
            commands::encrypt_note_cmd,
            commands::decrypt_note_cmd,
            // sharing / collaboration
            commands::create_share_cmd,
            commands::list_shares_cmd,
            commands::revoke_share_cmd,
            commands::grant_access_cmd,
            commands::shared_with_me_cmd,
            commands::add_comment_cmd,
            commands::list_comments_cmd,
            commands::resolve_comment_cmd,
            commands::set_presence_cmd,
            commands::get_presence_cmd,
            commands::clipper_info,
            mcp::claude_connector_info,
            mcp::claude_connector_add,
            // optional AI assistant
            commands::ai_get_settings,
            commands::ai_set_settings,
            commands::ai_build_prompt,
            commands::ai_apply_tags,
            commands::ai_apply_action_items,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Jotly application")
        .run(|app, event| {
            // Back up to the cloud folder on quit if anything changed, so a long
            // interval (e.g. every 10 hours) never loses the last session.
            if let tauri::RunEvent::Exit = event {
                folder_sync::flush();
                if let Ok(dir) = app.path().app_data_dir() {
                    cloud_backup::backup_if_changed(&dir);
                }
            }
        });
}

/// The window menu. On macOS the stock "About Jotly" item opens a bare system
/// panel, so it is replaced by an item that opens Jotly's own About window.
#[cfg(target_os = "macos")]
fn app_menu(handle: &tauri::AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    {
        use tauri::menu::{PredefinedMenuItem as P, Submenu};
        let about = MenuItem::with_id(handle, "about", "About Jotly", true, None::<&str>)?;
        let app_menu = Submenu::with_items(
            handle,
            "Jotly",
            true,
            &[
                &about,
                &P::separator(handle)?,
                &P::services(handle, None)?,
                &P::separator(handle)?,
                &P::hide(handle, None)?,
                &P::hide_others(handle, None)?,
                &P::show_all(handle, None)?,
                &P::separator(handle)?,
                &P::quit(handle, None)?,
            ],
        )?;
        let edit = Submenu::with_items(
            handle,
            "Edit",
            true,
            &[
                &P::undo(handle, None)?,
                &P::redo(handle, None)?,
                &P::separator(handle)?,
                &P::cut(handle, None)?,
                &P::copy(handle, None)?,
                &P::paste(handle, None)?,
                &P::select_all(handle, None)?,
            ],
        )?;
        let view = Submenu::with_items(handle, "View", true, &[&P::fullscreen(handle, None)?])?;
        let window = Submenu::with_items(
            handle,
            "Window",
            true,
            &[
                &P::minimize(handle, None)?,
                &P::maximize(handle, None)?,
                &P::separator(handle)?,
                &P::close_window(handle, None)?,
            ],
        )?;
        Menu::with_items(handle, &[&app_menu, &edit, &view, &window])
    }
}
