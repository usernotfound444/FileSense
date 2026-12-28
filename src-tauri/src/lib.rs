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
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let smoke = std::env::args().any(|a| a == "--filesense-smoke-test");
            let demo = std::env::args().any(|a| a == "--filesense-demo");
            let data = if smoke || demo {
                let variable = if smoke {
                    "FILESENSE_SMOKE_DIR"
                } else {
                    "FILESENSE_DEMO_DIR"
                };
                let p =
                    std::env::var_os(variable).ok_or("An isolated data directory is required")?;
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
            let index = safety::index_location(&data).map_err(std::io::Error::other)?;
            let db = db::Db::open(&index).map_err(std::io::Error::other)?;
            operations::reconcile(&db).map_err(std::io::Error::other)?;
            if demo {
                let fixture = data.join("Sample workspace");
                std::fs::create_dir(&fixture)?;
                for (folder, extension) in [
                    ("Documents", "pdf"),
                    ("Images", "png"),
                    ("Archives", "zip"),
                    ("Audio", "mp3"),
                    ("Projects", "rs"),
                ] {
                    let dir = fixture.join(folder);
                    std::fs::create_dir(&dir)?;
                    for n in 1..=6 {
                        let name = dir.join(format!("{folder} {n:02}.{extension}"));
                        std::fs::write(name, vec![n as u8; n * 256 * 1024])?;
                    }
                }
                scan::scan(
                    &db,
                    &fixture.to_string_lossy(),
                    &model::Settings::default(),
                    &AtomicBool::new(false),
                    |_| {},
                )
                .map_err(std::io::Error::other)?;
            }
            let state = AppState {
                db,
                data,
                task: Mutex::new(None),
                paused: Arc::new(AtomicBool::new(false)),
                plans: Mutex::new(Default::default()),
                index_monitor: Mutex::new(None),
                monitor: Mutex::new(Arc::new(AtomicBool::new(false))),
                operation_lock: Arc::new(Mutex::new(())),
                overview_cache: Arc::new(Mutex::new(None)),
                smoke,
                demo,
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
            if smoke || demo {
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
            commands::pause_task,
            commands::index_health,
            commands::index_storage,
            commands::compact_index,
            commands::migrate_index,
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
            commands::frontend_ready,
            commands::demo_mode
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
            let message:Vec<u16>=format!("FileSense could not start. Your index was preserved. Check free disk space and the index location.\n\n{error}").encode_utf16().chain(Some(0)).collect();
            let title: Vec<u16> = "FileSense startup error"
                .encode_utf16()
                .chain(Some(0))
                .collect();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    message.as_ptr(),
                    title.as_ptr(),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        #[cfg(not(windows))]
        eprintln!("FileSense startup error: {error}");
    }
}
