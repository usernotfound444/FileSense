use crate::{db::Db, model::*, safety};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use walkdir::WalkDir;

pub fn quick_excluded(path: &Path, root: &Path) -> bool {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let parts: Vec<String> = relative
        .components()
        .map(|p| p.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let first = parts.first().map(String::as_str).unwrap_or("");
    matches!(
        first,
        "windows"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "appdata"
            | "system volume information"
            | "$recycle.bin"
            | "recovery"
            | "boot"
            | "efi"
    ) || parts.iter().any(|s| {
        matches!(
            s.as_str(),
            "steamapps"
                | "xboxgames"
                | "epic games"
                | "gog games"
                | "node_modules"
                | ".git"
                | ".venv"
                | "appdata"
        )
    })
}
fn excluded(path: &Path, settings: &Settings) -> bool {
    let full = path.to_string_lossy().to_lowercase();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    settings
        .exclusions
        .iter()
        .filter(|s| !s.trim().is_empty())
        .any(|s| {
            let x = s.trim().trim_end_matches(['\\', '/']).to_lowercase();
            name == x || full == x || full.starts_with(&(x + "\\"))
        })
}
fn flush_dir(stack: &mut Vec<(PathBuf, FileRow, u64)>, batch: &mut Vec<FileRow>) {
    if let Some((_, mut row, total)) = stack.pop() {
        row.size = total;
        if let Some(parent) = stack.last_mut() {
            parent.2 = parent.2.saturating_add(total);
        }
        batch.push(row);
    }
}
pub fn scan(
    db: &Db,
    input: &str,
    settings: &Settings,
    cancel: &AtomicBool,
    progress: impl FnMut(Progress),
) -> Result<u64> {
    scan_scope(
        db,
        input,
        input,
        "deep",
        settings,
        cancel,
        &AtomicBool::new(false),
        true,
        progress,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn scan_scope(
    db: &Db,
    input: &str,
    indexed_root: &str,
    mode: &str,
    settings: &Settings,
    cancel: &AtomicBool,
    pause: &AtomicBool,
    register: bool,
    mut progress: impl FnMut(Progress),
) -> Result<u64> {
    if !matches!(mode, "quick" | "deep" | "custom" | "incremental") {
        return Err("Unknown scan mode".into());
    }
    let root = safety::clean_path(Path::new(input), true)?;
    let owner = safety::clean_path(Path::new(indexed_root), true)?;
    if !root.is_dir() || !root.starts_with(&owner) {
        return Err("Select a folder within the indexed location".into());
    }
    let root_s = root.to_string_lossy().into_owned();
    let owner_s = owner.to_string_lossy().into_owned();
    let generation = uuid::Uuid::new_v4().to_string();
    let old_size = if root != owner {
        db.folder_size(&root_s)?
    } else {
        None
    };
    db.begin_scan(&root_s, mode)?;
    let started = Instant::now();
    let mut last = Instant::now();
    let mut stats = ScanStats::default();
    let filtered = Cell::new(0u64);
    let filter_errors = Cell::new(0u64);
    let mut batch = Vec::with_capacity(1000);
    let mut stack: Vec<(PathBuf, FileRow, u64)> = Vec::new();
    let iter = WalkDir::new(&root)
        .follow_links(false)
        .max_open(32)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let keep = !excluded(e.path(), settings)
                && !(mode == "quick" && quick_excluded(e.path(), &owner))
                && match fs::symlink_metadata(e.path()) {
                    Ok(m) => !safety::redirected(&m) && !m.file_type().is_symlink(),
                    Err(_) => {
                        filter_errors.set(filter_errors.get() + 1);
                        false
                    }
                };
            if !keep {
                filtered.set(filtered.get() + 1);
            }
            keep
        });
    for entry in iter {
        while pause.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
            stats.paused = true;
            stats.elapsed_ms = started.elapsed().as_millis() as u64;
            progress(Progress {
                kind: "scan".into(),
                count: stats.files,
                path: root_s.clone(),
                done: false,
                message: None,
                stats: Some(stats.clone()),
            });
            std::thread::sleep(Duration::from_millis(500));
        }
        stats.paused = false;
        if cancel.load(Ordering::Relaxed) {
            return Err(
                "Scan cancelled. The index is partially updated; scan again to reconcile.".into(),
            );
        }
        let entry = match entry {
            Ok(e) => e,
            Err(_) => {
                stats.errors += 1;
                continue;
            }
        };
        while stack.len() > entry.depth() {
            flush_dir(&mut stack, &mut batch);
        }
        let m = match fs::symlink_metadata(entry.path()) {
            Ok(m) => m,
            Err(_) => {
                stats.errors += 1;
                continue;
            }
        };
        if safety::redirected(&m) || m.file_type().is_symlink() || (!m.is_file() && !m.is_dir()) {
            stats.skipped += 1;
            continue;
        }
        let p = entry.path();
        let row = FileRow {
            path: p.to_string_lossy().into_owned(),
            name: entry.file_name().to_string_lossy().into_owned(),
            ext: p
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase(),
            category: if m.is_dir() {
                "Folders".into()
            } else {
                category(p).into()
            },
            size: if m.is_dir() { 0 } else { m.len() },
            modified: timestamp(m.modified()),
            created: timestamp(m.created()),
            is_dir: m.is_dir(),
            allocated: allocated_size(p, &m),
        };
        if m.is_dir() {
            stats.folders += 1;
            stack.push((p.to_path_buf(), row, 0));
        } else {
            stats.files += 1;
            stats.bytes = stats.bytes.saturating_add(m.len());
            if let Some(parent) = stack.last_mut() {
                parent.2 = parent.2.saturating_add(m.len());
            }
            batch.push(row);
        }
        if batch.len() >= 1000 {
            db.batch(&batch, &owner_s, &generation)?;
            batch.clear();
        }
        if last.elapsed() > Duration::from_millis(250) {
            stats.elapsed_ms = started.elapsed().as_millis() as u64;
            progress(Progress {
                kind: "scan".into(),
                count: stats.files,
                path: p.to_string_lossy().into_owned(),
                done: false,
                message: None,
                stats: Some(stats.clone()),
            });
            last = Instant::now();
        }
    }
    while !stack.is_empty() {
        flush_dir(&mut stack, &mut batch);
        if batch.len() >= 1000 {
            db.batch(&batch, &owner_s, &generation)?;
            batch.clear();
        }
    }
    if !batch.is_empty() {
        db.batch(&batch, &owner_s, &generation)?;
    }
    // Preserve old rows when access was denied so an incomplete scan cannot erase the index.
    stats.skipped += filtered.get();
    stats.errors += filter_errors.get();
    if stats.errors == 0 {
        db.finish_scope(&root_s, &owner_s, &generation, register, mode, old_size)?;
    } else {
        if register {
            db.register_partial(&owner_s, mode)?;
        }
        db.mark_stale(&root_s, "Some locations were inaccessible")?;
        return Err("Scan incomplete. Existing entries were preserved; retry to reconcile.".into());
    }
    stats.elapsed_ms = started.elapsed().as_millis() as u64;
    let count = stats.files;
    progress(Progress {
        kind: "scan".into(),
        count,
        path: root_s,
        done: true,
        message: Some(format!(
            "Scan finished. {} files, {} folders, {} errors.",
            stats.files, stats.folders, stats.errors
        )),
        stats: Some(stats),
    });
    Ok(count)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_and_sizes() {
        let d = crate::test_support::tempdir();
        let root = d.path().join("files");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("a.txt"), b"hello").unwrap();
        let db = Db::open(&d.path().join("test.db")).unwrap();
        let stop = AtomicBool::new(true);
        assert!(scan(
            &db,
            root.to_str().unwrap(),
            &Settings::default(),
            &stop,
            |_| {}
        )
        .is_err());
        stop.store(false, Ordering::Relaxed);
        let mut files = 0;
        scan(
            &db,
            root.to_str().unwrap(),
            &Settings::default(),
            &stop,
            |p| {
                if p.done {
                    files = p.count
                }
            },
        )
        .unwrap();
        assert_eq!(files, 1);
        let size: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT size FROM files WHERE is_dir=1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(size, 5);
    }
    #[test]
    fn quick_scope_is_conservative() {
        assert!(quick_excluded(Path::new("C:\\Windows"), Path::new("C:\\")));
        assert!(!quick_excluded(
            Path::new("C:\\Users\\me\\Documents"),
            Path::new("C:\\")
        ));
    }
}
