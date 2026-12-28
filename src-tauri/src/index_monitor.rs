use crate::{
    db::{err, Db},
    model::*,
    safety,
};
use notify::{EventKind, RecursiveMode, Watcher};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use walkdir::WalkDir;

fn within(p: &Path, r: &Path) -> bool {
    let a = p.to_string_lossy().to_lowercase();
    let b = r
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_lowercase();
    a == b || a.starts_with(&(b + "\\"))
}
fn update(
    db: &Db,
    path: &Path,
    root: &Path,
    recurse: bool,
    settings: &Settings,
    stop: &AtomicBool,
) -> Result<()> {
    if !root.exists() {
        return Err("Indexed drive or root is unavailable".into());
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
    let excluded = settings
        .exclusions
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect::<Vec<_>>();
    if p.ancestors().take_while(|a| within(a, root)).any(|a| {
        excluded.iter().any(|x| {
            a.file_name()
                .map(|n| n.to_string_lossy().to_lowercase() == *x)
                .unwrap_or(false)
                || a.to_string_lossy().to_lowercase() == *x
        })
    }) {
        return Ok(());
    }
    let depth = if recurse { usize::MAX } else { 0 };
    for entry in WalkDir::new(&p)
        .follow_links(false)
        .max_depth(depth)
        .max_open(16)
        .into_iter()
        .filter_entry(|e| {
            let excluded_entry = e.path() != p
                && excluded.iter().any(|x| {
                    e.file_name().to_string_lossy().to_lowercase() == *x
                        || e.path().to_string_lossy().to_lowercase() == *x
                });
            !excluded_entry
                && fs::symlink_metadata(e.path())
                    .map(|m| !safety::redirected(&m) && !m.file_type().is_symlink())
                    .unwrap_or(false)
        })
    {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let e = entry.map_err(err)?;
        if e.path() != p
            && excluded
                .iter()
                .any(|x| e.file_name().to_string_lossy().to_lowercase() == *x)
        {
            continue;
        }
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
        let roots = match db.roots() {
            Ok(v) => v,
            Err(e) => {
                emit(Some(e));
                return;
            }
        };
        if roots.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(2048);
        let overflow = Arc::new(AtomicBool::new(false));
        let flag = overflow.clone();
        let mut watcher = match notify::recommended_watcher(move |event| {
            if tx.try_send(event).is_err() {
                flag.store(true, Ordering::Relaxed);
            }
        }) {
            Ok(w) => w,
            Err(e) => {
                emit(Some(format!("Index monitoring unavailable: {e}")));
                return;
            }
        };
        let roots: Vec<PathBuf> = roots.into_iter().map(PathBuf::from).collect();
        for root in &roots {
            if !root.exists() {
                continue;
            }
            if roots
                .iter()
                .any(|other| other != root && within(root, other))
            {
                continue;
            }
            if let Err(e) = watcher.watch(root, RecursiveMode::Recursive) {
                emit(Some(format!("Cannot monitor {}: {e}", root.display())));
            }
        }
        let mut pending: HashMap<PathBuf, bool> = HashMap::new();
        let mut last = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(Ok(event))
                    if matches!(
                        event.kind,
                        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                    ) =>
                {
                    let recurse = matches!(
                        event.kind,
                        EventKind::Create(_)
                            | EventKind::Modify(notify::event::ModifyKind::Name(_))
                    );
                    for p in event.paths {
                        if roots.iter().any(|r| within(&p, r)) {
                            pending
                                .entry(p)
                                .and_modify(|v| *v |= recurse)
                                .or_insert(recurse);
                        }
                    }
                }
                Ok(Err(e)) => emit(Some(format!("Index monitor error: {e}"))),
                _ => (),
            }
            if overflow.swap(false, Ordering::Relaxed) || pending.len() > 4096 {
                pending.clear();
                emit(Some(
                    "Index monitor overflowed. Rescan the affected locations.".into(),
                ));
            }
            if !pending.is_empty() && last.elapsed() > Duration::from_secs(2) {
                let changes = std::mem::take(&mut pending);
                let mut changed = false;
                for (path, recurse) in changes {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let root = roots
                        .iter()
                        .filter(|r| within(&path, r))
                        .max_by_key(|r| r.as_os_str().len());
                    if let Some(root) = root {
                        match update(&db, &path, root, recurse, &settings, &stop) {
                            Ok(()) => changed = true,
                            Err(e) => emit(Some(format!(
                                "Index update skipped for {}: {e}",
                                path.display()
                            ))),
                        }
                    }
                }
                if changed {
                    emit(None);
                }
                last = Instant::now();
            }
        }
    })
}
