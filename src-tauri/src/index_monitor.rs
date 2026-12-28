use crate::{
    db::{err, Db},
    model::*,
    safety, scan,
};
use notify::{EventKind, RecursiveMode, Watcher};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use walkdir::WalkDir;

fn watch_quick(w: &mut impl Watcher, root: &Path) -> notify::Result<()> {
    w.watch(root, RecursiveMode::NonRecursive)?;
    let Ok(entries) = fs::read_dir(root) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) || scan::quick_excluded(&p, root)
        {
            continue;
        }
        if p.file_name()
            .map(|n| n.eq_ignore_ascii_case("Users"))
            .unwrap_or(false)
        {
            w.watch(&p, RecursiveMode::NonRecursive)?;
            if let Ok(users) = fs::read_dir(&p) {
                for user in users.flatten() {
                    let home = user.path();
                    if !user.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        continue;
                    }
                    w.watch(&home, RecursiveMode::NonRecursive)?;
                    if let Ok(items) = fs::read_dir(&home) {
                        for item in items.flatten() {
                            let child = item.path();
                            if item.file_type().map(|t| t.is_dir()).unwrap_or(false)
                                && !scan::quick_excluded(&child, root)
                            {
                                w.watch(&child, RecursiveMode::Recursive)?;
                            }
                        }
                    }
                }
            }
        } else {
            w.watch(&p, RecursiveMode::Recursive)?;
        }
    }
    Ok(())
}

fn within(p: &Path, r: &Path) -> bool {
    let a = p.to_string_lossy().replace('/', "\\").to_lowercase();
    let b = r
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    a == b || a.starts_with(&(b + "\\"))
}
fn record_lost(paths: &mut HashSet<PathBuf>, events: Vec<PathBuf>, unknown: &AtomicBool) {
    for path in events {
        if paths.len() < 256 {
            paths.insert(path.parent().unwrap_or(&path).to_path_buf());
        } else {
            unknown.store(true, Ordering::Relaxed);
        }
    }
}
fn update(
    db: &Db,
    path: &Path,
    root: &Path,
    recurse: bool,
    mode: &str,
    settings: &Settings,
    stop: &AtomicBool,
) -> Result<()> {
    if !root.exists() {
        return Err("Indexed root is unavailable".into());
    }
    match fs::symlink_metadata(path) {
        Ok(_) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if path != root {
                db.remove_live(path, root)?;
            }
            return Ok(());
        }
        Err(e) => return Err(err(e)),
    }
    let p = safety::clean_path(path, true)?;
    if !within(&p, root) {
        return Err("Event is outside indexed root".into());
    }
    if mode == "quick" && scan::quick_excluded(&p, root) {
        return Ok(());
    }
    let excluded = |p: &Path| {
        settings
            .exclusions
            .iter()
            .filter(|x| !x.is_empty())
            .any(|x| {
                let x = x.trim_end_matches(['\\', '/']).to_lowercase();
                p.to_string_lossy().to_lowercase() == x
                    || p.file_name()
                        .map(|n| n.to_string_lossy().to_lowercase() == x)
                        .unwrap_or(false)
                    || p.to_string_lossy().to_lowercase().starts_with(&(x + "\\"))
            })
    };
    if p.ancestors().take_while(|a| within(a, root)).any(excluded) {
        return Ok(());
    }
    for entry in WalkDir::new(&p)
        .follow_links(false)
        .max_depth(if recurse { usize::MAX } else { 0 })
        .max_open(16)
        .into_iter()
        .filter_entry(|e| {
            !excluded(e.path())
                && !(mode == "quick" && scan::quick_excluded(e.path(), root))
                && fs::symlink_metadata(e.path())
                    .map(|m| !safety::redirected(&m) && !m.file_type().is_symlink())
                    .unwrap_or(false)
        })
    {
        if stop.load(Ordering::Relaxed) {
            return Err("Monitor stopped".into());
        }
        let e = entry.map_err(err)?;
        let m = fs::symlink_metadata(e.path()).map_err(err)?;
        if !m.is_file() && !m.is_dir() {
            continue;
        }
        let f = FileRow {
            path: e.path().to_string_lossy().into_owned(),
            name: e.file_name().to_string_lossy().into_owned(),
            ext: e
                .path()
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_ascii_lowercase(),
            category: if m.is_dir() {
                "Folders".into()
            } else {
                category(e.path()).into()
            },
            size: if m.is_dir() { 0 } else { m.len() },
            modified: timestamp(m.modified()),
            created: timestamp(m.created()),
            is_dir: m.is_dir(),
            allocated: allocated_size(e.path(), &m),
        };
        db.live_file(&f, &root.to_string_lossy())?;
    }
    Ok(())
}
pub fn start(
    db: Db,
    settings: Settings,
    stop: Arc<AtomicBool>,
    emit: impl Fn(Option<String>) + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        if !settings.indexing_enabled {
            return;
        }
        let roots: Vec<PathBuf> = match db.roots() {
            Ok(r) => r.into_iter().map(PathBuf::from).collect(),
            Err(e) => {
                emit(Some(e));
                return;
            }
        };
        if roots.is_empty() {
            return;
        }
        let modes: HashMap<PathBuf, String> = roots
            .iter()
            .map(|r| {
                (
                    r.clone(),
                    db.mode(&r.to_string_lossy())
                        .unwrap_or_else(|_| "deep".into()),
                )
            })
            .collect();
        let (tx, rx) = mpsc::sync_channel(2048);
        let lost: Arc<Mutex<HashSet<PathBuf>>> = Arc::new(Mutex::new(HashSet::new()));
        let unknown = Arc::new(AtomicBool::new(false));
        let (lost_cb, unknown_cb) = (lost.clone(), unknown.clone());
        let mut watcher =
            match notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Err(e) = tx.try_send(event) {
                    match e {
                        mpsc::TrySendError::Full(Ok(ev)) if !ev.paths.is_empty() => {
                            if let Ok(mut paths) = lost_cb.lock() {
                                record_lost(&mut paths, ev.paths, &unknown_cb);
                            }
                        }
                        _ => unknown_cb.store(true, Ordering::Relaxed),
                    }
                }
            }) {
                Ok(w) => w,
                Err(e) => {
                    emit(Some(format!("Index monitoring unavailable: {e}")));
                    return;
                }
            };
        for root in &roots {
            if roots
                .iter()
                .any(|other| other != root && within(root, other))
            {
                continue;
            }
            let watched = if modes.get(root).map(String::as_str) == Some("quick") {
                watch_quick(&mut watcher, root)
            } else {
                watcher.watch(root, RecursiveMode::Recursive)
            };
            if let Err(e) = watched {
                let msg = format!("Cannot monitor {}: {e}", root.display());
                let _ = db.mark_stale(&root.to_string_lossy(), &msg);
                emit(Some(msg));
            }
        }
        let mut pending: HashMap<PathBuf, bool> = HashMap::new();
        let mut reconcile: HashSet<PathBuf> = HashSet::new();
        let mut last = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(Ok(ev)) => {
                    if ev.need_rescan() {
                        unknown.store(true, Ordering::Relaxed);
                    }
                    if matches!(
                        ev.kind,
                        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                    ) {
                        let recurse = matches!(
                            ev.kind,
                            EventKind::Create(_)
                                | EventKind::Modify(notify::event::ModifyKind::Name(_))
                        );
                        for p in ev.paths {
                            if let Some(root) = roots
                                .iter()
                                .filter(|r| within(&p, r))
                                .max_by_key(|r| r.as_os_str().len())
                            {
                                if modes.get(root).map(String::as_str) == Some("quick")
                                    && recurse
                                    && p.is_dir()
                                    && !scan::quick_excluded(&p, root)
                                {
                                    let _ = watcher.watch(&p, RecursiveMode::Recursive);
                                }
                                pending
                                    .entry(p)
                                    .and_modify(|v| *v |= recurse)
                                    .or_insert(recurse);
                            }
                        }
                    }
                }
                Ok(Err(_)) => unknown.store(true, Ordering::Relaxed),
                _ => (),
            }
            if pending.len() > 4096 {
                for p in pending.keys() {
                    if reconcile.len() < 256 {
                        reconcile.insert(p.parent().unwrap_or(p).to_path_buf());
                    } else {
                        unknown.store(true, Ordering::Relaxed);
                    }
                }
                pending.clear();
            }
            if let Ok(mut l) = lost.lock() {
                reconcile.extend(l.drain());
            }
            if unknown.swap(false, Ordering::Relaxed) {
                reconcile.extend(roots.iter().cloned());
            }
            if last.elapsed() < Duration::from_secs(2) {
                continue;
            }
            if !reconcile.is_empty() {
                let dirs: Vec<_> = reconcile.drain().collect();
                let mut recovered: HashMap<PathBuf, bool> = HashMap::new();
                let current: HashSet<String> = db
                    .health()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|h| h.status == "current")
                    .map(|h| h.path)
                    .collect();
                for dir in &dirs {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if dirs.iter().any(|d| d != dir && within(dir, d)) {
                        continue;
                    }
                    if let Some(root) = roots
                        .iter()
                        .filter(|r| within(dir, r))
                        .max_by_key(|r| r.as_os_str().len())
                    {
                        let was_current = current.contains(root.to_string_lossy().as_ref());
                        let can_recover = was_current || dir == root;
                        recovered
                            .entry(root.clone())
                            .and_modify(|v| *v &= can_recover)
                            .or_insert(can_recover);
                        let _ =
                            db.mark_stale(&root.to_string_lossy(), "Reconciling monitor overflow");
                        emit(Some(format!("Reconciling changes in {}", dir.display())));
                        let mode = modes.get(root).map(String::as_str).unwrap_or("deep");
                        let result = if mode == "quick" && scan::quick_excluded(dir, root) {
                            Ok(())
                        } else if dir.is_dir() {
                            scan::scan_scope(
                                &db,
                                &dir.to_string_lossy(),
                                &root.to_string_lossy(),
                                mode,
                                &settings,
                                &stop,
                                &AtomicBool::new(false),
                                dir == root,
                                |_| {},
                            )
                            .map(|_| ())
                        } else {
                            update(&db, dir, root, false, mode, &settings, &stop)
                        };
                        match result {
                            Ok(()) => emit(None),
                            Err(e) => {
                                recovered.insert(root.clone(), false);
                                let _ = db.mark_stale(&root.to_string_lossy(), &e);
                                emit(Some(format!("Index reconciliation failed: {e}")));
                            }
                        }
                    }
                }
                for (root, valid) in recovered {
                    if valid {
                        let _ = db.set_current(&root.to_string_lossy());
                    }
                }
            }
            if !pending.is_empty() {
                let changes = std::mem::take(&mut pending);
                let mut changed = false;
                for (path, recurse) in changes {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Some(root) = roots
                        .iter()
                        .filter(|r| within(&path, r))
                        .max_by_key(|r| r.as_os_str().len())
                    {
                        match update(
                            &db,
                            &path,
                            root,
                            recurse,
                            modes.get(root).map(String::as_str).unwrap_or("deep"),
                            &settings,
                            &stop,
                        ) {
                            Ok(()) => changed = true,
                            Err(e) => {
                                let _ = db.mark_stale(&root.to_string_lossy(), &e);
                                emit(Some(format!("Index update failed: {e}")));
                            }
                        }
                    }
                }
                if changed {
                    emit(None)
                }
            }
            last = Instant::now();
        }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overflow_is_bounded_and_requests_fallback() {
        let mut paths = HashSet::new();
        let unknown = AtomicBool::new(false);
        let events = (0..300)
            .map(|i| PathBuf::from(format!("C:\\folder-{i}\\file.txt")))
            .collect();
        record_lost(&mut paths, events, &unknown);
        assert_eq!(paths.len(), 256);
        assert!(unknown.load(Ordering::Relaxed));
    }
    #[test]
    fn root_boundaries_do_not_match_siblings() {
        assert!(within(Path::new("C:\\data\\file"), Path::new("C:\\data")));
        assert!(!within(
            Path::new("C:\\database\\file"),
            Path::new("C:\\data")
        ));
    }
}
