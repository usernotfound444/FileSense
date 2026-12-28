mod model;
mod db;
mod safety;
mod scan;
mod search;
mod duplicates;
mod operations;
mod organizer;
mod monitor;
mod commands;

use tauri::Manager;
use commands::AppState;
use std::sync::{Mutex,Arc,atomic::AtomicBool};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data=app.path().app_data_dir()?;
            std::fs::create_dir_all(&data)?;
            let db=db::Db::open(&data.join("filesense.sqlite3")).map_err(std::io::Error::other)?;
            let state=AppState{db,data,task:Mutex::new(None),plans:Mutex::new(Default::default()),
                monitor:Mutex::new(Arc::new(AtomicBool::new(false))),operation_lock:Arc::new(Mutex::new(()))};
            state.restart_monitor(app.handle()).map_err(std::io::Error::other)?;
            app.manage(state);Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::drives,commands::settings,commands::save_settings,commands::overview,
            commands::search_files,commands::folder_children,commands::start_task,commands::cancel_task,
            commands::duplicate_groups,commands::cleanup_candidates,commands::preview_operations,
            commands::execute_operations,commands::undo_operation,commands::history,commands::organizer_preview,
            commands::get_rules,commands::save_rule,commands::delete_rule,commands::pending_rules,
            commands::dismiss_pending,commands::pick_folder,commands::export_activity,commands::clear_index,commands::open_item
        ])
        .run(tauri::generate_context!())
        .expect("Failed to start FileSense");
}
