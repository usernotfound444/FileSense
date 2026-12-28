use crate::{db::{Db,err},model::*,scan,search,duplicates,operations::{self,Request,Plan,Preview},organizer,monitor,safety};
use std::{collections::HashMap,path::{Path,PathBuf},sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}}};
use tauri::{AppHandle,Emitter,Manager,State};
use tauri_plugin_dialog::DialogExt;

pub struct AppState {
    pub db:Db,pub data:PathBuf,pub task:Mutex<Option<Arc<AtomicBool>>>,
    pub plans:Mutex<HashMap<String,Plan>>,pub monitor:Mutex<Arc<AtomicBool>>,
    pub operation_lock:Arc<Mutex<()>>,
}
impl AppState {
    pub fn settings(&self) -> Result<Settings> {
        let mut s=self.db.settings()?;s.protected.push(self.data.to_string_lossy().into_owned());Ok(s)
    }
    pub fn restart_monitor(&self,app:&AppHandle) -> Result<()> {
        let mut stop=self.monitor.lock().map_err(err)?;stop.store(true,Ordering::Relaxed);
        *stop=Arc::new(AtomicBool::new(false));let token=stop.clone();let handle=app.clone();
        monitor::start(self.db.clone(),token,move |s|{let _=handle.emit("filesense-notice",s);});Ok(())
    }
}
async fn blocking<T:Send+'static>(f:impl FnOnce()->Result<T>+Send+'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}
#[derive(serde::Serialize)]
#[serde(rename_all="camelCase")]
pub struct Drive {name:String,path:String,filesystem:String,total:u64,free:u64}
#[tauri::command]
pub fn drives() -> Result<Vec<Drive>> {
    let disks=sysinfo::Disks::new_with_refreshed_list();
    Ok(disks.list().iter().filter(|d|d.total_space()>0).map(|d|Drive{name:d.name().to_string_lossy().into_owned(),path:d.mount_point().to_string_lossy().into_owned(),filesystem:d.file_system().to_string_lossy().into_owned(),total:d.total_space(),free:d.available_space()}).collect())
}
#[tauri::command]
pub fn settings(state:State<'_,AppState>) -> Result<Settings> {state.db.settings()}
#[tauri::command]
pub fn save_settings(app:AppHandle,state:State<'_,AppState>,mut settings:Settings) -> Result<Settings> {
    if !matches!(settings.theme.as_str(),"dark"|"light"|"system") {return Err("Invalid theme".into());}
    settings.max_workers=settings.max_workers.clamp(1,8);
    state.db.save_settings(&settings)?;state.restart_monitor(&app)?;Ok(settings)
}
#[tauri::command]
pub fn overview(state:State<'_,AppState>) -> Result<search::Overview> {search::overview(&state.db)}
#[tauri::command]
pub fn search_files(state:State<'_,AppState>,query:String,offset:usize,sort:String) -> Result<Vec<FileRow>> {search::search(&state.db,&query,offset,100,&sort)}
#[tauri::command]
pub fn folder_children(state:State<'_,AppState>,path:String,sort:String) -> Result<Vec<FileRow>> {search::children(&state.db,&path,&sort)}
#[tauri::command]
pub fn start_task(app:AppHandle,state:State<'_,AppState>,kind:String,path:Option<String>) -> Result<()> {
    let settings=state.settings()?;
    if !settings.indexing_enabled {return Err("Indexing is disabled in Settings".into());}
    if !matches!(kind.as_str(),"scan"|"duplicates") {return Err("Unknown task".into());}
    if kind=="scan" && path.as_deref().unwrap_or("").is_empty() {return Err("Select a scan location".into());}
    let mut active=state.task.lock().map_err(err)?;
    if active.is_some() {return Err("A background task is already running".into());}
    let cancel=Arc::new(AtomicBool::new(false));*active=Some(cancel.clone());let db=state.db.clone();let handle=app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let event=|p:Progress|{let _=handle.emit("filesense-progress",p);};
        let result=if kind=="scan" {scan::scan(&db,path.as_deref().unwrap_or(""),&settings,&cancel,event).map(|_|())}
            else {duplicates::find(&db,&cancel,event)};
        if let Err(e)=result {let _=handle.emit("filesense-progress",Progress{kind:kind.clone(),count:0,path:String::new(),done:true,message:Some(e)});}
        if let Some(s)=handle.try_state::<AppState>() {if let Ok(mut t)=s.task.lock(){*t=None;}}
    }); Ok(())
}
#[tauri::command]
pub fn cancel_task(state:State<'_,AppState>) -> Result<()> {
    if let Some(t)=state.task.lock().map_err(err)?.as_ref() {t.store(true,Ordering::Relaxed);}Ok(())
}
#[tauri::command]
pub fn duplicate_groups(state:State<'_,AppState>,offset:usize) -> Result<Vec<duplicates::Group>> {duplicates::groups(&state.db,offset)}
#[tauri::command]
pub fn cleanup_candidates(state:State<'_,AppState>,offset:usize) -> Result<Vec<Candidate>> {operations::cleanup(&state.db,offset)}
#[tauri::command]
pub async fn preview_operations(state:State<'_,AppState>,requests:Vec<Request>) -> Result<Preview> {
    let settings=state.settings()?;
    let plan=blocking(move ||operations::prepare(requests,&settings)).await?;
    let token=uuid::Uuid::new_v4().to_string();
    let items=plan.items.iter().map(|p|Proposal{source:p.source.to_string_lossy().into_owned(),destination:p.destination.to_string_lossy().into_owned(),kind:p.request.kind.clone(),reason:"Validated operation".into()}).collect();
    let mut plans=state.plans.lock().map_err(err)?;plans.clear();plans.insert(token.clone(),plan);
    Ok(Preview{token,items})
}
#[tauri::command]
pub async fn execute_operations(app:AppHandle,state:State<'_,AppState>,token:String) -> Result<Vec<Operation>> {
    let plan=state.plans.lock().map_err(err)?.remove(&token).ok_or("Preview expired. Create another preview.")?;
    let db=state.db.clone();let settings=state.settings()?;let lock=state.operation_lock.clone();
    let result=blocking(move || {let _guard=lock.lock().map_err(err)?;operations::execute(&db,plan,&settings)}).await;
    let _=app.emit("filesense-notice","Operation history updated. Rescan affected folders to refresh storage totals.");
    result
}
#[tauri::command]
pub async fn undo_operation(state:State<'_,AppState>,id:String) -> Result<()> {
    let db=state.db.clone();let settings=state.settings()?;let lock=state.operation_lock.clone();
    blocking(move ||{let _guard=lock.lock().map_err(err)?;operations::undo(&db,&id,&settings)}).await
}
#[tauri::command]
pub fn history(state:State<'_,AppState>,offset:usize) -> Result<Vec<Operation>> {operations::history(&state.db,offset)}
#[tauri::command]
pub async fn organizer_preview(state:State<'_,AppState>,options:organizer::Options) -> Result<Vec<Request>> {
    let settings=state.settings()?;blocking(move ||organizer::propose(options,&settings)).await
}
#[tauri::command]
pub fn get_rules(state:State<'_,AppState>) -> Result<Vec<Rule>> {monitor::rules(&state.db)}
#[tauri::command]
pub fn save_rule(app:AppHandle,state:State<'_,AppState>,rule:Rule,activate:bool) -> Result<Rule> {
    let r=monitor::save(&state.db,rule,activate)?;state.restart_monitor(&app)?;Ok(r)
}
#[tauri::command]
pub fn delete_rule(app:AppHandle,state:State<'_,AppState>,id:String) -> Result<()> {
    state.db.lock()?.execute("DELETE FROM rules WHERE id=?1",[id]).map_err(err)?;state.restart_monitor(&app)
}
#[tauri::command]
pub fn pending_rules(state:State<'_,AppState>) -> Result<Vec<Request>> {monitor::pending(&state.db)}
#[tauri::command]
pub fn dismiss_pending(state:State<'_,AppState>,source:String) -> Result<()> {monitor::clear_pending(&state.db,&source)}
#[tauri::command]
pub async fn pick_folder(app:AppHandle) -> Result<Option<String>> {
    blocking(move || {
        app.dialog().file().blocking_pick_folder().map(|p|p.into_path().map(|x|x.to_string_lossy().into_owned()).map_err(err)).transpose()
    }).await
}
#[tauri::command]
pub async fn export_activity(app:AppHandle,state:State<'_,AppState>) -> Result<bool> {
    let db=state.db.clone();
    blocking(move || {
        let Some(p)=app.dialog().file().set_file_name("filesense-activity.json").blocking_save_file() else {return Ok(false)};
        let path=p.into_path().map_err(err)?;
        let mut records=vec![];let mut offset=0;
        loop {let page=operations::history(&db,offset)?;let n=page.len();records.extend(page);if n<100 {break;}offset+=n;}
        let text=serde_json::to_vec_pretty(&records).map_err(err)?;
        use std::io::Write;
        let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e|format!("Choose a new output file. {e}"))?;
        file.write_all(&text).map_err(err)?;Ok(true)
    }).await
}
#[tauri::command]
pub fn clear_index(state:State<'_,AppState>,confirmed:bool) -> Result<()> {
    if !confirmed {return Err("Confirmation required".into());}
    if state.task.lock().map_err(err)?.is_some() {return Err("Cancel the active task first".into());}
    state.db.lock()?.execute_batch("DELETE FROM hashes; DELETE FROM files; VACUUM;").map_err(err)?;Ok(())
}
#[tauri::command]
pub fn open_item(state:State<'_,AppState>,path:String,folder:bool) -> Result<()> {
    let exists:bool=state.db.lock()?.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE path=?1)",[&path],|r|r.get(0)).map_err(err)?;
    if !exists {return Err("Only indexed items can be opened".into());}
    let p=safety::clean_path(Path::new(&path),true)?;
    let target=if folder && p.is_file() {p.parent().ok_or("No parent folder")?.to_path_buf()} else {p};
    if !target.is_dir() {
        let ext=target.extension().and_then(|x|x.to_str()).unwrap_or("").to_ascii_lowercase();
        if matches!(ext.as_str(),"exe"|"msi"|"msix"|"bat"|"cmd"|"ps1"|"lnk"|"com"|"scr"|"vbs"|"js"|"hta"|"url"|"reg"|"dll") {return Err("Opening executable or shortcut files is blocked".into());}
    }
    #[cfg(windows)] {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let wide:Vec<u16>=target.as_os_str().encode_wide().chain(Some(0)).collect();
        let verb:Vec<u16>="open".encode_utf16().chain(Some(0)).collect();
        let result=unsafe {ShellExecuteW(std::ptr::null_mut(),verb.as_ptr(),wide.as_ptr(),std::ptr::null(),std::ptr::null(),1)};
        if result as isize<=32 {return Err("Windows could not open this item".into());}
    }
    #[cfg(not(windows))] return Err("Opening items is supported on Windows".into());
    #[allow(unreachable_code)] Ok(())
}

