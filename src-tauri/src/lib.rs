mod commands;
mod db;
mod duplicates;
mod index_monitor;
mod model;
mod monitor;
mod operations;
mod organizer;
mod safety;
mod scan;
mod search;
#[cfg(test)]
mod test_support;

use commands::AppState;
use std::sync::{atomic::AtomicBool, Arc, Mutex};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let smoke = std::env::args().any(|a| a == "--filesense-smoke-test");
            let data = if smoke {
                let p = std::env::var_os("FILESENSE_SMOKE_DIR")
                    .ok_or("FILESENSE_SMOKE_DIR is required")?;
                let path = safety::clean_path(std::path::Path::new(&p), true)
                    .map_err(std::io::Error::other)?;
                if !path.is_dir() || std::fs::read_dir(&path)?.next().is_some() {
                    return Err(std::io::Error::other("Smoke directory must be empty").into());
                }
                path
            } else {
                app.path().app_data_dir()?
            };
            std::fs::create_dir_all(&data)?;
            let smoke_webview = data.join("webview");
            let db =
                db::Db::open(&data.join("filesense.sqlite3")).map_err(std::io::Error::other)?;
            let state = AppState {
                db,
                data,
                task: Mutex::new(None),
                plans: Mutex::new(Default::default()),
                index_monitor: Mutex::new(None),
                monitor: Mutex::new(Arc::new(AtomicBool::new(false))),
                operation_lock: Arc::new(Mutex::new(())),
                smoke,
            };
            state
                .restart_monitor(app.handle())
                .map_err(std::io::Error::other)?;
            state
                .restart_index(app.handle())
                .map_err(std::io::Error::other)?;
            app.manage(state);
            let mut builder = tauri::WebviewWindowBuilder::from_config(
                app.handle(),
                &app.config().app.windows[0],
            )?;
            if smoke {
                builder = builder.data_directory(smoke_webview);
            }
            let window = builder.build()?;
            if !smoke {
                window.show()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::drives,
            commands::known_folders,
            commands::settings,
            commands::save_settings,
            commands::overview,
            commands::search_files,
            commands::folder_children,
            commands::start_task,
            commands::cancel_task,
            commands::duplicate_groups,
            commands::cleanup_candidates,
            commands::preview_operations,
            commands::execute_operations,
            commands::undo_operation,
            commands::history,
            commands::organizer_preview,
            commands::get_rules,
            commands::save_rule,
            commands::delete_rule,
            commands::pending_rules,
            commands::dismiss_pending,
            commands::pick_folder,
            commands::export_activity,
            commands::clear_index,
            commands::open_item,
            commands::preview_file,
            commands::frontend_ready
        ])
        .run(tauri::generate_context!())
        .expect("Failed to start FileSense");
}
