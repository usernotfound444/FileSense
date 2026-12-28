use crate::{
    db::{err, file_row, Db, FIELDS},
    model::*,
    safety,
};
use rusqlite::{params, OptionalExtension};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

fn hash_batch(
    paths: &[String],
    partial: bool,
    workers: usize,
    cancel: &AtomicBool,
) -> Vec<(String, String)> {
    use std::sync::{atomic::AtomicUsize, Mutex};
    let cursor = AtomicUsize::new(0);
    let output = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers.clamp(1, 8).min(paths.len()) {
            scope.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let i = cursor.fetch_add(1, Ordering::Relaxed);
                let Some(p) = paths.get(i) else { break };
                if let Ok(h) = hash(Path::new(p), partial) {
                    output.lock().unwrap().push((p.clone(), h));
                }
            });
        }
    });
    output.into_inner().unwrap()
}

fn hash(path: &Path, partial: bool) -> Result<String> {
    let checked = safety::clean_path(path, true)?;
    let path = checked.as_path();
    let before = safety::identity(path)?;
    if before.links > 1 {
        return Err("Hard-linked files are excluded".into());
    }
    let mut f = File::open(path).map_err(err)?;
    let mut h = blake3::Hasher::new();
    let mut buf = [0u8; 65536];
    if partial {
        h.update(&before.size.to_le_bytes());
        let n = f.read(&mut buf).map_err(err)?;
        h.update(&buf[..n]);
        if before.size > 65536 {
            f.seek(SeekFrom::End(-65536)).map_err(err)?;
            let n = f.read(&mut buf).map_err(err)?;
            h.update(&buf[..n]);
        }
    } else {
        loop {
            let n = f.read(&mut buf).map_err(err)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
    }
    if before != safety::identity(path)? {
        return Err("File changed while hashing".into());
    }
    Ok(h.finalize().to_hex().to_string())
}
pub fn find(
    db: &Db,
    cancel: &AtomicBool,
    workers: usize,
    mut progress: impl FnMut(Progress),
) -> Result<()> {
    {
        let c = db.lock()?;
        c.execute_batch("DROP TABLE IF EXISTS temp.partial; DROP TABLE IF EXISTS temp.candidate_sizes; DROP TABLE IF EXISTS temp.full_candidates; DROP TABLE IF EXISTS temp.full_hashes;
            CREATE TEMP TABLE candidate_sizes(size INTEGER PRIMARY KEY);
            INSERT INTO candidate_sizes SELECT size FROM files WHERE is_dir=0 GROUP BY size HAVING count(*)>1;
            CREATE TEMP TABLE partial(path TEXT PRIMARY KEY, hash TEXT NOT NULL);
            CREATE INDEX temp.partial_hash ON partial(hash);
            CREATE TEMP TABLE full_hashes(path TEXT PRIMARY KEY,hash TEXT NOT NULL);").map_err(err)?;
    }
    let mut cursor = String::new();
    let mut count = 0u64;
    let mut last = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Duplicate search cancelled".into());
        }
        let paths: Vec<String> = {
            let c = db.lock()?;
            let mut q=c.prepare("SELECT path FROM files WHERE is_dir=0 AND path>?1 AND size IN (SELECT size FROM candidate_sizes) ORDER BY path LIMIT 500").map_err(err)?;
            let it = q.query_map([&cursor], |r| r.get(0)).map_err(err)?;
            it.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?
        };
        if paths.is_empty() {
            break;
        }
        cursor = paths.last().cloned().unwrap_or_default();
        let hashed = hash_batch(&paths, true, workers, cancel);
        {
            let mut c = db.lock()?;
            let tx = c.transaction().map_err(err)?;
            for (p, h) in hashed {
                tx.execute(
                    "INSERT OR REPLACE INTO partial VALUES(?1,?2)",
                    params![p, h],
                )
                .map_err(err)?;
            }
            tx.commit().map_err(err)?;
        }
        for p in paths {
            count += 1;
            if last.elapsed() > Duration::from_millis(250) {
                progress(Progress {
                    kind: "duplicates".into(),
                    count,
                    path: p,
                    done: false,
                    message: None,
                    stats: None,
                });
                last = Instant::now();
            }
        }
    }
    db.lock()?.execute_batch("CREATE TEMP TABLE full_candidates(path TEXT PRIMARY KEY); INSERT INTO full_candidates SELECT path FROM partial WHERE hash IN (SELECT hash FROM partial GROUP BY hash HAVING count(*)>1);").map_err(err)?;
    cursor.clear();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Duplicate search cancelled".into());
        }
        let paths: Vec<String> = {
            let c = db.lock()?;
            let mut q = c
                .prepare("SELECT path FROM full_candidates WHERE path>?1 ORDER BY path LIMIT 500")
                .map_err(err)?;
            let it = q.query_map([&cursor], |r| r.get(0)).map_err(err)?;
            it.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?
        };
        if paths.is_empty() {
            break;
        }
        cursor = paths.last().cloned().unwrap_or_default();
        let hashed = hash_batch(&paths, false, workers, cancel);
        let mut c = db.lock()?;
        let tx = c.transaction().map_err(err)?;
        for (p, h) in hashed {
            tx.execute(
                "INSERT OR REPLACE INTO full_hashes VALUES(?1,?2)",
                params![p, h],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
    }
    db.lock()?
        .execute_batch("BEGIN IMMEDIATE; DELETE FROM hashes; INSERT INTO hashes SELECT path,hash FROM full_hashes WHERE path IN (SELECT path FROM files); COMMIT;
        DROP TABLE partial; DROP TABLE candidate_sizes; DROP TABLE full_candidates; DROP TABLE full_hashes;")
        .map_err(err)?;
    progress(Progress {
        kind: "duplicates".into(),
        count,
        path: String::new(),
        done: true,
        message: Some("Duplicate search complete".into()),
        stats: None,
    });
    Ok(())
}
#[derive(serde::Serialize)]
pub struct Group {
    pub hash: String,
    pub files: Vec<FileRow>,
    pub size: u64,
}
pub fn groups(db: &Db, offset: usize) -> Result<Vec<Group>> {
    let c = db.lock()?;
    let hashes: Vec<String> = {
        let mut q=c.prepare("SELECT hash FROM hashes GROUP BY hash HAVING count(*)>1 ORDER BY hash LIMIT 50 OFFSET ?1").map_err(err)?;
        let it = q.query_map([offset as i64], |r| r.get(0)).map_err(err)?;
        it.collect::<rusqlite::Result<_>>().map_err(err)?
    };
    let mut out = vec![];
    for hash in hashes {
        let sql=format!("SELECT {} FROM files WHERE path IN (SELECT path FROM hashes WHERE hash=?1) ORDER BY path",FIELDS);
        let mut q = c.prepare(&sql).map_err(err)?;
        let it = q.query_map([&hash], file_row).map_err(err)?;
        let files = it.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
        let size = files.first().map(|f| f.size).unwrap_or(0);
        out.push(Group { hash, files, size });
    }
    Ok(out)
}
pub fn verify_pair(a: &Path, b: &Path) -> Result<()> {
    let x = safety::identity(a)?;
    let y = safety::identity(b)?;
    if x.size != y.size
        || (x.volume == y.volume && x.index == y.index)
        || x.links > 1
        || y.links > 1
    {
        return Err("Files are no longer independent duplicate candidates".into());
    }
    if hash(a, false)? != hash(b, false)? {
        return Err("Files no longer match".into());
    }
    Ok(())
}
#[allow(dead_code)]
fn _lookup(db: &Db, p: &str) -> Result<Option<String>> {
    db.lock()?
        .query_row("SELECT hash FROM hashes WHERE path=?1", [p], |r| r.get(0))
        .optional()
        .map_err(err)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hard_links_are_not_independent_copies() {
        let dir = crate::test_support::tempdir();
        let a = dir.path().join("a.txt");
        let b = dir.path().join("b.txt");
        std::fs::write(&a, b"synthetic").unwrap();
        std::fs::hard_link(&a, &b).unwrap();
        assert!(verify_pair(&a, &b).is_err());
        assert!(safety::validate_source(&a, &Settings::default()).is_err());
    }
    #[test]
    fn verifies_content() {
        let d = crate::test_support::tempdir();
        let a = d.path().join("a");
        let b = d.path().join("b");
        std::fs::write(&a, b"one").unwrap();
        std::fs::write(&b, b"two").unwrap();
        assert!(verify_pair(&a, &b).is_err());
        std::fs::write(&b, b"one").unwrap();
        assert!(verify_pair(&a, &b).is_ok());
    }
    #[test]
    fn staged_detection_groups_only_equal_files() {
        let d = crate::test_support::tempdir();
        let root = d.path().join("files");
        std::fs::create_dir(&root).unwrap();
        for (name, content) in [
            ("a.txt", b"same".as_slice()),
            ("b.txt", b"same".as_slice()),
            ("c.txt", b"diff".as_slice()),
        ] {
            std::fs::write(root.join(name), content).unwrap();
        }
        let db = Db::open(&d.path().join("index.sqlite")).unwrap();
        crate::scan::scan(
            &db,
            root.to_str().unwrap(),
            &Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        find(&db, &AtomicBool::new(false), 2, |_| {}).unwrap();
        let found = groups(&db, 0).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].files.len(), 2);
    }
}
