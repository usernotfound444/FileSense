use crate::{
    db::{err, Db},
    duplicates, index_monitor,
    model::*,
    monitor,
    operations::{self, Plan, Preview, Request},
    organizer, safety, scan, search,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

pub struct AppState {
    pub db: Db,
    pub data: PathBuf,
    pub task: Mutex<Option<Arc<AtomicBool>>>,
    pub paused: Arc<AtomicBool>,
    pub plans: Mutex<HashMap<String, Plan>>,
    pub monitor: Mutex<Arc<AtomicBool>>,
    pub index_monitor: Mutex<Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>>,
    pub operation_lock: Arc<Mutex<()>>,
    pub overview_cache: Arc<Mutex<Option<(std::time::Instant, search::Overview)>>>,
    pub smoke: bool,
    pub demo: bool,
}
impl AppState {
    pub fn settings(&self) -> Result<Settings> {
        let mut s = self.db.settings()?;
        s.protected.push(self.data.to_string_lossy().into_owned());
        s.exclusions.push(self.data.to_string_lossy().into_owned());
        let index = self.db.path()?.to_string_lossy().into_owned();
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let path = format!("{index}{suffix}");
            s.protected.push(path.clone());
            s.exclusions.push(path);
        }
        Ok(s)
    }
    pub fn restart_monitor(&self, app: &AppHandle) -> Result<()> {
        let mut stop = self.monitor.lock().map_err(err)?;
        stop.store(true, Ordering::Relaxed);
        *stop = Arc::new(AtomicBool::new(false));
        let token = stop.clone();
        let handle = app.clone();
        monitor::start(
            self.db.clone(),
            self.settings()?,
            token,
            self.operation_lock.clone(),
            move |s| {
                let _ = handle.emit("filesense-notice", s);
            },
        );
        Ok(())
    }
    pub fn stop_index(&self) -> Result<()> {
        if let Some((stop, thread)) = self.index_monitor.lock().map_err(err)?.take() {
            stop.store(true, Ordering::Relaxed);
            thread
                .join()
                .map_err(|_| "Index monitor stopped unexpectedly".to_string())?;
        }
        Ok(())
    }
    pub fn restart_index(&self, app: &AppHandle) -> Result<()> {
        self.stop_index()?;
        let stop = Arc::new(AtomicBool::new(false));
        let handle = app.clone();
        let thread = index_monitor::start(
            self.db.clone(),
            self.settings()?,
            stop.clone(),
            move |message| {
                if let Some(s) = message {
                    let _ = handle.emit("filesense-notice", s);
                } else {
                    let _ = handle.emit("filesense-index-changed", ());
                }
            },
        );
        *self.index_monitor.lock().map_err(err)? = Some((stop, thread));
        Ok(())
    }
}
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    name: String,
    path: String,
    filesystem: String,
    total: u64,
    free: u64,
}
#[tauri::command]
pub async fn drives() -> Result<Vec<Drive>> {
    blocking(move || {
        let disks = sysinfo::Disks::new_with_refreshed_list();
        Ok(disks
            .list()
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| Drive {
                name: d.name().to_string_lossy().into_owned(),
                path: d.mount_point().to_string_lossy().into_owned(),
                filesystem: d.file_system().to_string_lossy().into_owned(),
                total: d.total_space(),
                free: d.available_space(),
            })
            .collect())
    })
    .await
}
#[tauri::command]
pub fn known_folders(app: AppHandle) -> Result<(String, String)> {
    let downloads = app.path().download_dir().map_err(err)?;
    let documents = app.path().document_dir().map_err(err)?;
    Ok((
        downloads.to_string_lossy().into_owned(),
        documents.to_string_lossy().into_owned(),
    ))
}
#[tauri::command]
pub fn settings(state: State<'_, AppState>) -> Result<Settings> {
    state.db.settings()
}
#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> Result<Settings> {
    if !matches!(settings.theme.as_str(), "dark" | "light" | "system") {
        return Err("Invalid theme".into());
    }
    settings.max_workers = settings.max_workers.clamp(1, 8);
    state.db.save_settings(&settings)?;
    state.restart_monitor(&app)?;
    if state.task.lock().map_err(err)?.is_none() {
        state.restart_index(&app)?;
    }
    Ok(settings)
}
#[tauri::command]
pub async fn overview(state: State<'_, AppState>) -> Result<search::Overview> {
    let db = state.db.clone();
    let cache = state.overview_cache.clone();
    blocking(move || {
        let mut entry = cache.lock().map_err(err)?;
        if let Some((time, value)) = &*entry {
            if time.elapsed() < std::time::Duration::from_secs(30) {
                return Ok(value.clone());
            }
        }
        let value = search::overview(&db)?;
        *entry = Some((std::time::Instant::now(), value.clone()));
        Ok(value)
    })
    .await
}
#[tauri::command]
pub async fn search_files(
    state: State<'_, AppState>,
    query: String,
    offset: usize,
    sort: String,
) -> Result<Vec<FileRow>> {
    let db = state.db.clone();
    blocking(move || search::search(&db, &query, offset, 100, &sort)).await
}
#[tauri::command]
pub async fn folder_children(
    state: State<'_, AppState>,
    path: String,
    sort: String,
) -> Result<Vec<FileRow>> {
    let db = state.db.clone();
    blocking(move || search::children(&db, &path, &sort)).await
}
#[tauri::command]
pub fn start_task(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    path: Option<String>,
    mode: Option<String>,
) -> Result<()> {
    let settings = state.settings()?;
    if !settings.indexing_enabled {
        return Err("Indexing is disabled in Settings".into());
    }
    if !matches!(kind.as_str(), "scan" | "duplicates") {
        return Err("Unknown task".into());
    }
    if kind == "scan" && path.as_deref().unwrap_or("").is_empty() {
        return Err("Select a scan location".into());
    }
    let mode = mode.unwrap_or_else(|| "custom".into());
    if !matches!(mode.as_str(), "quick" | "deep" | "custom" | "incremental") {
        return Err("Invalid scan mode".into());
    }
    let mut active = state.task.lock().map_err(err)?;
    if active.is_some() {
        return Err("A background task is already running".into());
    }
    if kind == "scan" {
        state.stop_index()?;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *active = Some(cancel.clone());
    let db = state.db.clone();
    let paused = state.paused.clone();
    paused.store(false, Ordering::Relaxed);
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let event = |p: Progress| {
            let _ = handle.emit("filesense-progress", p);
        };
        let result = if kind == "scan" {
            (|| {
                let root = safety::clean_path(Path::new(path.as_deref().unwrap_or("")), true)?;
                let roots = db.roots()?;
                let owner = roots
                    .iter()
                    .filter(|r| root.starts_with(Path::new(r)))
                    .max_by_key(|r| r.len());
                if mode == "incremental"
                    && owner.is_none()
                    && !db
                        .health()?
                        .iter()
                        .any(|h| h.path == root.to_string_lossy())
                {
                    return Err("Scan this location first".into());
                }
                let owner = owner
                    .cloned()
                    .unwrap_or_else(|| root.to_string_lossy().into_owned());
                let effective = if mode == "incremental" {
                    db.mode(&owner)?
                } else {
                    mode.clone()
                };
                let register = root == Path::new(&owner);
                let result = scan::scan_scope(
                    &db,
                    &root.to_string_lossy(),
                    &owner,
                    &effective,
                    &settings,
                    &cancel,
                    &paused,
                    register,
                    event,
                );
                if let Err(ref e) = result {
                    let _ = db.mark_stale(&root.to_string_lossy(), e);
                }
                result.map(|_| ())
            })()
        } else {
            duplicates::find(&db, &cancel, settings.max_workers, event)
        };
        if let Err(e) = result {
            let _ = handle.emit(
                "filesense-progress",
                Progress {
                    kind: kind.clone(),
                    count: 0,
                    path: String::new(),
                    done: true,
                    message: Some(e),
                    stats: None,
                },
            );
        }
        if let Some(s) = handle.try_state::<AppState>() {
            if let Ok(mut cache) = s.overview_cache.lock() {
                *cache = None;
            }
            if kind == "scan" {
                if let Err(e) = s.restart_index(&handle) {
                    let _ = handle.emit("filesense-notice", e);
                }
            }
            if let Ok(mut t) = s.task.lock() {
                *t = None;
            }
        }
    });
    Ok(())
}
#[tauri::command]
pub fn cancel_task(state: State<'_, AppState>) -> Result<()> {
    if let Some(t) = state.task.lock().map_err(err)?.as_ref() {
        t.store(true, Ordering::Relaxed);
    }
    Ok(())
}
#[tauri::command]
pub fn pause_task(state: State<'_, AppState>, paused: bool) -> Result<()> {
    if state.task.lock().map_err(err)?.is_none() {
        return Err("No task is active".into());
    }
    state.paused.store(paused, Ordering::Relaxed);
    Ok(())
}
#[tauri::command]
pub fn index_health(state: State<'_, AppState>) -> Result<Vec<Health>> {
    state.db.health()
}
#[tauri::command]
pub async fn index_storage(state: State<'_, AppState>, maintain: bool) -> Result<Storage> {
    let db = state.db.clone();
    blocking(move || db.storage(&db.path()?, maintain)).await
}
#[tauri::command]
pub async fn compact_index(
    app: AppHandle,
    state: State<'_, AppState>,
    confirmed: bool,
) -> Result<Storage> {
    if !confirmed {
        return Err("Confirmation required".into());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut task = state.task.lock().map_err(err)?;
        if task.is_some() {
            return Err("Wait for the active task".into());
        }
        *task = Some(cancel);
    }
    let db = state.db.clone();
    let result = blocking(move || {
        db.compact()?;
        db.storage(&db.path()?, true)
    })
    .await;
    *state.task.lock().map_err(err)? = None;
    let _ = app.emit("filesense-index-changed", ());
    result
}
#[tauri::command]
pub async fn migrate_index(
    app: AppHandle,
    state: State<'_, AppState>,
    folder: String,
    confirmed: bool,
) -> Result<Storage> {
    if !confirmed {
        return Err("Confirmation required".into());
    }
    let folder = safety::clean_path(Path::new(&folder), true)?;
    safety::fixed_local(&folder)?;
    if !folder.is_dir() || safety::protected(&folder, &state.settings()?) {
        return Err("Choose an unprotected local folder".into());
    }
    {
        let mut task = state.task.lock().map_err(err)?;
        if task.is_some() {
            return Err("Wait for the active task".into());
        }
        *task = Some(Arc::new(AtomicBool::new(false)));
    }
    let result = async {
        state.stop_index()?;
        state
            .monitor
            .lock()
            .map_err(err)?
            .store(true, Ordering::Relaxed);
        let db = state.db.clone();
        let pointer = state.data.join("index-location.json");
        let lock = state.operation_lock.clone();
        blocking(move || {
            let _guard = lock.lock().map_err(err)?;
            let path = db.migrate(&folder, &pointer)?;
            db.storage(&path, true)
        })
        .await
    }
    .await;
    *state.task.lock().map_err(err)? = None;
    let _ = state.restart_index(&app);
    let _ = state.restart_monitor(&app);
    let _ = app.emit("filesense-index-changed", ());
    result
}
#[tauri::command]
pub async fn duplicate_groups(
    state: State<'_, AppState>,
    offset: usize,
) -> Result<Vec<duplicates::Group>> {
    let db = state.db.clone();
    blocking(move || duplicates::groups(&db, offset)).await
}
#[tauri::command]
pub async fn cleanup_candidates(
    state: State<'_, AppState>,
    offset: usize,
) -> Result<Vec<Candidate>> {
    let db = state.db.clone();
    let settings = state.settings()?;
    blocking(move || operations::cleanup(&db, offset, &settings)).await
}
#[tauri::command]
pub async fn preview_operations(
    state: State<'_, AppState>,
    requests: Vec<Request>,
) -> Result<Preview> {
    let settings = state.settings()?;
    let plan = blocking(move || operations::prepare(requests, &settings)).await?;
    let token = uuid::Uuid::new_v4().to_string();
    let items = plan
        .items
        .iter()
        .map(|p| Proposal {
            source: p.source.to_string_lossy().into_owned(),
            destination: p.destination.to_string_lossy().into_owned(),
            kind: p.request.kind.clone(),
            reason: "Validated operation".into(),
        })
        .collect();
    let mut plans = state.plans.lock().map_err(err)?;
    plans.clear();
    plans.insert(token.clone(), plan);
    Ok(Preview { token, items })
}
#[tauri::command]
pub async fn execute_operations(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> Result<Vec<Operation>> {
    let plan = state
        .plans
        .lock()
        .map_err(err)?
        .remove(&token)
        .ok_or("Preview expired. Create another preview.")?;
    let db = state.db.clone();
    let settings = state.settings()?;
    let lock = state.operation_lock.clone();
    let result = blocking(move || {
        let _guard = lock.lock().map_err(err)?;
        let result = operations::execute(&db, plan, &settings)?;
        for op in &result {
            if op.status == "completed" {
                monitor::clear_pending(&db, &op.original)?;
            }
        }
        Ok(result)
    })
    .await;
    let _ = app.emit(
        "filesense-notice",
        "Operation history updated. Rescan affected folders to refresh storage totals.",
    );
    result
}
#[tauri::command]
pub async fn undo_operation(state: State<'_, AppState>, id: String) -> Result<()> {
    let db = state.db.clone();
    let settings = state.settings()?;
    let lock = state.operation_lock.clone();
    blocking(move || {
        let _guard = lock.lock().map_err(err)?;
        operations::undo(&db, &id, &settings)
    })
    .await
}
#[tauri::command]
pub async fn history(state: State<'_, AppState>, offset: usize) -> Result<Vec<Operation>> {
    let db = state.db.clone();
    blocking(move || operations::history(&db, offset)).await
}
#[tauri::command]
pub async fn organizer_preview(
    state: State<'_, AppState>,
    options: organizer::Options,
) -> Result<Vec<Request>> {
    let settings = state.settings()?;
    blocking(move || organizer::propose(options, &settings)).await
}
#[tauri::command]
pub fn get_rules(state: State<'_, AppState>) -> Result<Vec<Rule>> {
    monitor::rules(&state.db)
}
#[tauri::command]
pub fn save_rule(
    app: AppHandle,
    state: State<'_, AppState>,
    rule: Rule,
    activate: bool,
) -> Result<Rule> {
    let r = monitor::save(&state.db, rule, activate, &state.settings()?)?;
    state.restart_monitor(&app)?;
    Ok(r)
}
#[tauri::command]
pub fn delete_rule(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    state
        .db
        .lock()?
        .execute("DELETE FROM rules WHERE id=?1", [id])
        .map_err(err)?;
    state.restart_monitor(&app)
}
#[tauri::command]
pub fn pending_rules(state: State<'_, AppState>) -> Result<Vec<Request>> {
    monitor::pending(&state.db)
}
#[tauri::command]
pub fn dismiss_pending(state: State<'_, AppState>, source: String) -> Result<()> {
    monitor::clear_pending(&state.db, &source)
}
#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<String>> {
    blocking(move || {
        app.dialog()
            .file()
            .blocking_pick_folder()
            .map(|p| {
                p.into_path()
                    .map(|x| x.to_string_lossy().into_owned())
                    .map_err(err)
            })
            .transpose()
    })
    .await
}
#[tauri::command]
pub async fn export_activity(app: AppHandle, state: State<'_, AppState>) -> Result<bool> {
    let db = state.db.clone();
    blocking(move || {
        let Some(p) = app
            .dialog()
            .file()
            .set_file_name("filesense-activity.json")
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let path = p.into_path().map_err(err)?;
        let mut records = vec![];
        let mut offset = 0;
        loop {
            let page = operations::history(&db, offset)?;
            let n = page.len();
            records.extend(page);
            if n < 100 {
                break;
            }
            offset += n;
        }
        let text = serde_json::to_vec_pretty(&records).map_err(err)?;
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("Choose a new output file. {e}"))?;
        file.write_all(&text).map_err(err)?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub fn clear_index(state: State<'_, AppState>, confirmed: bool) -> Result<()> {
    if !confirmed {
        return Err("Confirmation required".into());
    }
    if state.task.lock().map_err(err)?.is_some() {
        return Err("Cancel the active task first".into());
    }
    state.stop_index()?;
    state
        .db
        .lock()?
        .execute_batch("DELETE FROM hashes; DELETE FROM files; DELETE FROM scan_roots; VACUUM;")
        .map_err(err)?;
    *state.overview_cache.lock().map_err(err)? = None;
    Ok(())
}
#[tauri::command]
pub fn open_item(state: State<'_, AppState>, path: String, folder: bool) -> Result<()> {
    let exists: bool = state
        .db
        .lock()?
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM files WHERE path=?1)",
            [&path],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !exists {
        return Err("Only indexed items can be opened".into());
    }
    let p = safety::clean_path(Path::new(&path), true)?;
    let target = if folder && p.is_file() {
        p.parent().ok_or("No parent folder")?.to_path_buf()
    } else {
        p
    };
    if !target.is_dir() {
        let ext = target
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "pdf"
                | "txt"
                | "md"
                | "csv"
                | "json"
                | "doc"
                | "docx"
                | "xls"
                | "xlsx"
                | "ppt"
                | "pptx"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "bmp"
                | "heic"
                | "mp4"
                | "mkv"
                | "mov"
                | "avi"
                | "webm"
                | "mp3"
                | "wav"
                | "flac"
                | "m4a"
                | "ogg"
                | "zip"
                | "7z"
                | "rar"
                | "tar"
                | "gz"
                | "epub"
                | "mobi"
                | "rtf"
                | "odt"
                | "ods"
                | "odp"
        ) {
            return Err("Opening this file type through Windows is blocked".into());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let wide: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
        let verb: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                wide.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if result as isize <= 32 {
            return Err("Windows could not open this item".into());
        }
    }
    #[cfg(not(windows))]
    return Err("Opening items is supported on Windows".into());
    #[allow(unreachable_code)]
    Ok(())
}

#[derive(serde::Serialize)]
pub struct FilePreview {
    pub kind: String,
    pub content: String,
    pub truncated: bool,
}

#[tauri::command]
pub async fn preview_file(state: State<'_, AppState>, path: String) -> Result<FilePreview> {
    let db = state.db.clone();
    blocking(move || {
        use base64::Engine;
        use std::io::Read;
        let indexed: bool = db
            .lock()?
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM files WHERE path=?1 AND is_dir=0)",
                [&path],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !indexed {
            return Err("Only indexed files can be previewed".into());
        }
        let p = safety::clean_path(Path::new(&path), true)?;
        let before = safety::identity(&p)?;
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mime = match ext.as_str() {
            "png" => Some("image/png"),
            "jpg" | "jpeg" => Some("image/jpeg"),
            "gif" => Some("image/gif"),
            "webp" => Some("image/webp"),
            "bmp" => Some("image/bmp"),
            _ => None,
        };
        let (kind, limit) = if mime.is_some() {
            ("image", 4 * 1024 * 1024)
        } else if matches!(
            ext.as_str(),
            "txt" | "md" | "csv" | "json" | "rs" | "ts" | "tsx" | "py" | "log" | "yaml" | "toml"
        ) {
            ("text", 64 * 1024)
        } else {
            return Err("This file type has no built-in preview".into());
        };
        if kind == "image" && before.size > limit {
            return Err("Image exceeds the 4 MB preview limit".into());
        }
        let mut buf = Vec::new();
        std::fs::File::open(&p)
            .map_err(err)?
            .take(limit + 1)
            .read_to_end(&mut buf)
            .map_err(err)?;
        if before != safety::identity(&p)? {
            return Err("File changed during preview".into());
        }
        let truncated = buf.len() as u64 > limit;
        buf.truncate(limit as usize);
        let content = if let Some(mime) = mime {
            format!(
                "data:{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(buf)
            )
        } else {
            String::from_utf8_lossy(&buf).into_owned()
        };
        Ok(FilePreview {
            kind: kind.into(),
            content,
            truncated,
        })
    })
    .await
}

#[tauri::command]
pub fn demo_mode(state: State<'_, AppState>) -> Option<(String, String)> {
    if !state.demo {
        return None;
    }
    let page = if std::env::args().any(|a| a == "--filesense-demo-storage") {
        "storage"
    } else {
        "overview"
    };
    Some((
        page.into(),
        state
            .data
            .join("Sample workspace")
            .to_string_lossy()
            .into_owned(),
    ))
}
#[tauri::command]
pub async fn frontend_ready(app: AppHandle, state: State<'_, AppState>) -> Result<bool> {
    if !state.smoke {
        return Ok(false);
    }
    let db = state.db.clone();
    let data = state.data.clone();
    let result=blocking(move || {
        let fixture=data.join(format!("fixture-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir(&fixture).map_err(err)?;
        std::fs::write(fixture.join("sample-a.txt"),b"FileSense smoke test").map_err(err)?;
        std::fs::write(fixture.join("sample-b.txt"),b"FileSense smoke test").map_err(err)?;
        let stop=AtomicBool::new(false);
        let count=scan::scan(&db,&fixture.to_string_lossy(),&Settings::default(),&stop,|_|{})?;
        duplicates::find(&db,&stop,2,|_|{})?;
        let groups=duplicates::groups(&db,0)?;
        let matches=search::search(&db,"name:sample",0,100,"name")?;
        if count!=2 || groups.is_empty() || matches.len()!=2 {
            return Err("Smoke test results did not match the fixture".into());
        }
        std::fs::write(data.join("smoke-ok.txt"),format!("Frontend ready. Scanned {count} files, found {} duplicate group(s) and {} search results.",groups.len(),matches.len())).map_err(err)?;
        Ok(true)
    }).await;
    match &result {
        Ok(_) => app.exit(0),
        Err(e) => {
            let _ = std::fs::write(state.data.join("smoke-error.txt"), e);
            app.exit(1);
        }
    }
    result
}
