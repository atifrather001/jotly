#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::Manager;
use tracing::info;

mod app_state;
mod clipper;
mod cloud_backup;
mod commands;
mod reminders;

use app_state::AppState;

fn main() {
    tauri::Builder::<tauri::Wry>::default()
        .plugin(tauri_plugin_log::Builder::default().build())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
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

            // Loopback web-clipper channel (127.0.0.1, OS-assigned port).
            let token = uuid::Uuid::now_v7().to_string().replace('-', "");
            match clipper::start(db_path.clone(), data_dir.join("blobs-root"), token.clone()) {
                Ok(srv) => {
                    state.set_clipper(srv.addr.port(), token);
                    info!("web clipper loopback on 127.0.0.1:{}", srv.addr.port());
                }
                Err(e) => tracing::warn!("web clipper failed to start: {e}"),
            }

            state.load_ai_settings();
            app.manage(state);

            // System tray / menu-bar agent.
            let new_note = MenuItem::with_id(app, "new_note", "New note", true, None::<&str>)?;
            let new_task = MenuItem::with_id(app, "new_task", "New task", true, None::<&str>)?;
            let capture = MenuItem::with_id(app, "capture", "Quick capture", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit Jotly", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&new_note, &new_task, &capture, &quit])?;

            let _tray = TrayIconBuilder::with_id("jotly-tray")
                .icon(app.default_window_icon().unwrap().clone())
                .icon_as_template(false)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "quit" => app.exit(0),
                    "capture" => {
                        if let Some(win) = app.get_webview_window("capture") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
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
            commands::third_party_licenses,
            commands::get_cloud_backup,
            commands::set_cloud_backup,
            commands::run_cloud_backup,
            commands::detect_cloud_folders,
            commands::list_cloud_snapshots,
            commands::restore_cloud_snapshot,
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
            // optional AI assistant
            commands::ai_get_settings,
            commands::ai_set_settings,
            commands::ai_build_prompt,
            commands::ai_apply_tags,
            commands::ai_apply_action_items,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Jotly application");
}
