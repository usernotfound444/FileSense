use crate::{
    db::{err, Db},
    model::*,
    safety,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use walkdir::WalkDir;

pub fn scan(
    db: &Db,
    input: &str,
    settings: &Settings,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result<u64> {
    let root = safety::clean_path(Path::new(input), true)?;
    if !root.is_dir() {
        return Err("Select a folder or drive to scan".into());
    }
    let root_s = root.to_string_lossy().to_string();
    let generation = uuid::Uuid::new_v4().to_string();
    let mut batch = Vec::with_capacity(500);
    let mut dirs: HashMap<PathBuf, (FileRow, u64)> = HashMap::new();
    let mut count = 0u64;
    let mut skipped = 0u64;
    let mut last = Instant::now();
    let excludes: Vec<String> = settings
        .exclusions
        .iter()
        .map(|s| s.to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let iter = WalkDir::new(&root)
        .follow_links(false)
        .max_open(32)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            !excludes
                .iter()
                .any(|x| name == *x || e.path().to_string_lossy().to_lowercase() == *x)
                && fs::symlink_metadata(e.path())
                    .map(|m| !safety::redirected(&m) && !m.file_type().is_symlink())
                    .unwrap_or(false)
        });
    for entry in iter {
        if cancel.load(Ordering::Relaxed) {
            return Err("Scan cancelled. Indexed results may be incomplete.".into());
        }
        let entry = match entry {
            Ok(e) => e,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let m = match fs::symlink_metadata(entry.path()) {
            Ok(m) => m,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        if safety::redirected(&m) || m.file_type().is_symlink() || (!m.is_file() && !m.is_dir()) {
            continue;
        }
        let path = entry.path();
        let is_dir = m.is_dir();
        let f = FileRow {
            path: path.to_string_lossy().into_owned(),
            name: entry.file_name().to_string_lossy().into_owned(),
            ext: path
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_ascii_lowercase(),
            category: if is_dir {
                "Folders".into()
            } else {
                category(path).into()
            },
            size: if is_dir { 0 } else { m.len() },
            modified: timestamp(m.modified()),
            created: timestamp(m.created()),
            is_dir,
            allocated: allocated_size(path, &m),
        };
        if is_dir {
            dirs.insert(path.to_path_buf(), (f, 0));
        } else {
            for ancestor in path.ancestors().skip(1) {
                if let Some((_, total)) = dirs.get_mut(ancestor) {
                    *total = total.saturating_add(m.len());
                }
                if ancestor == root {
                    break;
                }
            }
            batch.push(f);
            count += 1;
            if batch.len() >= 500 {
                db.batch(&batch, &root_s, &generation)?;
                batch.clear();
            }
        }
        if last.elapsed() > Duration::from_millis(250) {
            progress(Progress {
                kind: "scan".into(),
                count,
                path: path.to_string_lossy().into_owned(),
                done: false,
                message: None,
            });
            last = Instant::now();
        }
    }
    if !batch.is_empty() {
        db.batch(&batch, &root_s, &generation)?;
    }
    for (_, (mut f, size)) in dirs {
        f.size = size;
        batch.push(f);
        if batch.len() >= 500 {
            db.batch(&batch, &root_s, &generation)?;
            batch.clear();
        }
    }
    if !batch.is_empty() {
        db.batch(&batch, &root_s, &generation)?;
    }
    db.finish_scan(&root_s, &generation)?;
    db.lock()?.execute("DELETE FROM hashes", []).map_err(err)?;
    progress(Progress {
        kind: "scan".into(),
        count,
        path: root_s,
        done: true,
        message: Some(format!(
            "Scan complete. {skipped} inaccessible entries skipped."
        )),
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
        assert_eq!(
            scan(
                &db,
                root.to_str().unwrap(),
                &Settings::default(),
                &stop,
                |_| {}
            )
            .unwrap(),
            1
        );
        let size: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT size FROM files WHERE is_dir=1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(size, 5);
    }
}
