use crate::{
    db::{err, Db},
    duplicates,
    model::*,
    safety::{self, Identity},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub source: String,
    pub destination: String,
    pub kind: String,
    pub retain: Option<String>,
}
#[derive(Clone)]
pub struct Planned {
    pub request: Request,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub identity: Identity,
    pub retain: Option<(PathBuf, Identity)>,
}
pub struct Plan {
    pub created: Instant,
    pub items: Vec<Planned>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub token: String,
    pub items: Vec<Proposal>,
}

pub fn prepare(requests: Vec<Request>, settings: &Settings) -> Result<Plan> {
    if requests.is_empty() || requests.len() > 500 {
        return Err("Select between 1 and 500 files".into());
    }
    let mut items = vec![];
    let mut sources = std::collections::HashSet::new();
    let mut targets = std::collections::HashSet::new();
    for req in requests {
        if !matches!(req.kind.as_str(), "move" | "copy" | "rename" | "recycle") {
            return Err("Unsupported operation".into());
        }
        let (source, id) = safety::validate_source(Path::new(&req.source), settings)?;
        safety::fixed_local(&source)?;
        if !sources.insert(source.to_string_lossy().to_lowercase()) {
            return Err("A source was selected twice".into());
        }
        let destination = if req.kind == "recycle" {
            PathBuf::new()
        } else {
            let dest = safety::validate_destination(Path::new(&req.destination), settings)?;
            safety::fixed_local(&dest)?;
            if dest.exists() {
                return Err(format!("Destination already exists: {}", dest.display()));
            }
            if !targets.insert(dest.to_string_lossy().to_lowercase()) {
                return Err("Two operations have the same destination".into());
            }
            if req.kind == "rename" && dest.parent() != source.parent() {
                return Err("Rename must stay in the same folder".into());
            }
            dest
        };
        let retain = if let Some(r) = &req.retain {
            if req.kind != "recycle" {
                return Err("Retained copy is only valid for duplicate cleanup".into());
            }
            let (p, i) = safety::validate_source(Path::new(r), settings)?;
            duplicates::verify_pair(&source, &p)?;
            Some((p, i))
        } else {
            None
        };
        items.push(Planned {
            request: req,
            source,
            destination,
            identity: id,
            retain,
        });
    }
    // A retained copy must never also be a source in the same batch.
    for item in &items {
        if let Some((p, _)) = &item.retain {
            if sources.contains(&p.to_string_lossy().to_lowercase()) {
                return Err("A retained duplicate is also selected for removal".into());
            }
        }
    }
    Ok(Plan {
        created: Instant::now(),
        items,
    })
}
fn fingerprint(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p).map_err(err)?;
    let mut h = blake3::Hasher::new();
    let mut buf = [0; 65536];
    loop {
        let n = f.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().to_hex().to_string())
}
#[derive(Serialize, Deserialize)]
struct Stamp {
    identity: Identity,
    hash: String,
}
fn stamp(p: &Path) -> Result<Stamp> {
    let checked = safety::clean_path(p, true)?;
    let p = checked.as_path();
    let id = safety::identity(p)?;
    let hash = fingerprint(p)?;
    if id != safety::identity(p)? {
        return Err("File changed during verification".into());
    }
    Ok(Stamp { identity: id, hash })
}
fn copy_new(a: &Path, b: &Path) -> Result<()> {
    let mut input = fs::File::open(a).map_err(err)?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(b)
        .map_err(err)?;
    std::io::copy(&mut input, &mut output).map_err(|e| {
        format!(
            "Copy failed. A partial file may remain at {}. {e}",
            b.display()
        )
    })?;
    output.flush().map_err(err)?;
    output.sync_all().map_err(err)?;
    Ok(())
}
#[cfg(windows)]
fn move_new(a: &Path, b: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;
    let a_root = a
        .ancestors()
        .last()
        .ok_or("Source drive unavailable")?
        .to_string_lossy()
        .to_ascii_lowercase();
    let b_root = b
        .ancestors()
        .last()
        .ok_or("Destination drive unavailable")?
        .to_string_lossy()
        .to_ascii_lowercase();
    if a_root != b_root {
        return Err("Cross-volume moves are disabled. Copy and verify the file instead.".into());
    }
    let aa: Vec<u16> = a.as_os_str().encode_wide().chain(Some(0)).collect();
    let bb: Vec<u16> = b.as_os_str().encode_wide().chain(Some(0)).collect();
    if unsafe { MoveFileW(aa.as_ptr(), bb.as_ptr()) } == 0 {
        return Err(format!(
            "Move failed. Cross-drive moves are unsupported. {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}
#[cfg(not(windows))]
fn move_new(a: &Path, b: &Path) -> Result<()> {
    fs::hard_link(a, b).map_err(err)?;
    if safety::identity(a)? != safety::identity(b)? {
        return Err("Move verification failed".into());
    }
    fs::remove_file(a).map_err(err)
}
fn apply(item: &Planned, settings: &Settings) -> Result<Option<Stamp>> {
    let (src, id) = safety::validate_source(&item.source, settings)?;
    if id != item.identity {
        return Err("Source changed after preview. Create a new preview.".into());
    }
    if let Some((p, expected)) = &item.retain {
        let (_, actual) = safety::validate_source(p, settings)?;
        if &actual != expected {
            return Err("Retained copy changed after preview".into());
        }
        duplicates::verify_pair(&src, p)?;
    }
    match item.request.kind.as_str() {
        "recycle" => {
            if safety::validate_source(&src, settings)?.1 != id {
                return Err("Source changed during verification".into());
            }
            if let Some((p, expected)) = &item.retain {
                if &safety::validate_source(p, settings)?.1 != expected {
                    return Err("Retained copy changed during verification".into());
                }
            }
            trash::delete(&src).map_err(err)?;
            Ok(None)
        }
        "move" | "rename" | "copy" => {
            safety::ensure_parent(&item.destination, settings)?;
            let dest = safety::validate_destination(&item.destination, settings)?;
            if dest.exists() {
                return Err("Destination appeared after preview".into());
            }
            if safety::validate_source(&src, settings)?.1 != id {
                return Err("Source changed before the operation".into());
            }
            if item.request.kind == "copy" {
                copy_new(&src, &dest)?;
                if id != safety::identity(&src)? || fingerprint(&src)? != fingerprint(&dest)? {
                    return Err(
                        "Copy verification failed. Review the destination in Activity History."
                            .into(),
                    );
                }
            } else {
                move_new(&src, &dest)?;
            }
            Ok(Some(stamp(&dest)?))
        }
        _ => Err("Unsupported operation".into()),
    }
}
pub fn execute(db: &Db, plan: Plan, settings: &Settings) -> Result<Vec<Operation>> {
    if plan.created.elapsed() > Duration::from_secs(900) {
        return Err("Preview expired. Create a new preview.".into());
    }
    let mut results = vec![];
    for item in plan.items {
        let id = uuid::Uuid::new_v4().to_string();
        let ts = now();
        let original = item.source.to_string_lossy().into_owned();
        let destination = item.destination.to_string_lossy().into_owned();
        let kind = item.request.kind.clone();
        let source_stamp = stamp(&item.source).and_then(|s| {
            if s.identity != item.identity {
                return Err("Source changed after preview".into());
            }
            serde_json::to_string(&s).map_err(err)
        });
        db.lock()?.execute("INSERT INTO journal(id,timestamp,kind,original,destination,status,source_stamp) VALUES(?1,?2,?3,?4,?5,'pending',?6)",rusqlite::params![id,ts,kind,original,destination,source_stamp.as_ref().ok()]).map_err(err)?;
        let outcome = source_stamp.and_then(|_| apply(&item, settings));
        let (status, error, stamp) = match outcome {
            Ok(s) => (
                "completed".to_string(),
                None,
                s.map(|v| serde_json::to_string(&v).map_err(err))
                    .transpose()?,
            ),
            Err(e) => ("failed".to_string(), Some(e), None),
        };
        db.lock()?
            .execute(
                "UPDATE journal SET status=?1,error=?2,identity=?3 WHERE id=?4",
                rusqlite::params![status, error, stamp, id],
            )
            .map_err(err)?;
        results.push(Operation {
            id,
            timestamp: ts,
            kind: kind.clone(),
            original,
            destination,
            status: status.clone(),
            error,
            undo_eligible: status == "completed" && kind != "recycle",
        });
    }
    Ok(results)
}
pub fn reconcile(db: &Db) -> Result<()> {
    let pending: Vec<(String, String, String, String, Option<String>)> = {
        let c = db.lock()?;
        let mut q=c.prepare("SELECT id,kind,original,destination,source_stamp FROM journal WHERE status='pending'").map_err(err)?;
        let rows = q
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .map_err(err)?;
        rows.collect::<rusqlite::Result<_>>().map_err(err)?
    };
    for (id, kind, original, destination, raw) in pending {
        let mut status = "interrupted";
        let mut detail =
            "Review original and destination in Explorer. The operation could not be verified."
                .to_string();
        let mut recovered = None;
        if let Some(expected) = raw.and_then(|r| serde_json::from_str::<Stamp>(&r).ok()) {
            let source = Path::new(&original);
            let dest = Path::new(&destination);
            if matches!(kind.as_str(), "move" | "rename") && !source.exists() && dest.exists() {
                if let Ok(p) = safety::clean_path(dest, true) {
                    if safety::fixed_local(&p).is_ok() {
                        if let Ok(s) = stamp(&p) {
                            if s.identity == expected.identity && s.hash == expected.hash {
                                recovered = Some(serde_json::to_string(&s).map_err(err)?);
                                status = "completed";
                                detail = "Recovered and verified after interruption".into();
                            }
                        }
                    }
                }
            } else if source.exists() && (destination.is_empty() || !dest.exists()) {
                if let Ok(p) = safety::clean_path(source, true) {
                    if let Ok(s) = stamp(&p) {
                        if s.identity == expected.identity && s.hash == expected.hash {
                            status = "failed";
                            detail = "Application stopped before the change was applied".into();
                        }
                    }
                }
            }
        }
        db.lock()?
            .execute(
                "UPDATE journal SET status=?1,error=?2,identity=?3 WHERE id=?4",
                rusqlite::params![status, detail, recovered, id],
            )
            .map_err(err)?;
    }
    Ok(())
}
pub fn history(db: &Db, offset: usize) -> Result<Vec<Operation>> {
    let c = db.lock()?;
    let mut q=c.prepare("SELECT id,timestamp,kind,original,destination,status,error FROM journal ORDER BY timestamp DESC,rowid DESC LIMIT 100 OFFSET ?1").map_err(err)?;
    let it = q
        .query_map([offset as i64], |r| {
            let kind: String = r.get(2)?;
            let status: String = r.get(5)?;
            Ok(Operation {
                id: r.get(0)?,
                timestamp: r.get(1)?,
                undo_eligible: status == "completed" && kind != "recycle",
                kind,
                original: r.get(3)?,
                destination: r.get(4)?,
                status,
                error: r.get(6)?,
            })
        })
        .map_err(err)?;
    it.collect::<rusqlite::Result<_>>().map_err(err)
}
pub fn undo(db: &Db, id: &str, settings: &Settings) -> Result<()> {
    let (kind,original,dest,raw):(String,String,String,String)=db.lock()?.query_row("SELECT kind,original,destination,identity FROM journal WHERE id=?1 AND status='completed' AND identity IS NOT NULL",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(err)?;
    let expected: Stamp = serde_json::from_str(&raw).map_err(err)?;
    let (p, actual) = safety::validate_source(Path::new(&dest), settings)?;
    if actual != expected.identity
        || fingerprint(&p)? != expected.hash
        || safety::identity(&p)? != expected.identity
    {
        return Err("Destination has changed. Undo was blocked.".into());
    }
    if kind == "copy" {
        trash::delete(&p).map_err(err)?;
    } else if kind == "move" || kind == "rename" {
        let target = safety::validate_destination(Path::new(&original), settings)?;
        safety::fixed_local(&target)?;
        if target.exists() {
            return Err("Original path is occupied. Undo was blocked.".into());
        }
        move_new(&p, &target)?;
    } else {
        return Err("This operation cannot be undone here".into());
    }
    db.lock()?
        .execute("UPDATE journal SET status='undone' WHERE id=?1", [id])
        .map_err(err)?;
    Ok(())
}
pub fn cleanup(db: &Db, offset: usize, settings: &Settings) -> Result<Vec<Candidate>> {
    let c = db.lock()?;
    let sql=format!("WITH duplicate_paths AS (SELECT path FROM hashes WHERE hash IN (SELECT hash FROM hashes GROUP BY hash HAVING count(*)>1)) SELECT {},path IN (SELECT path FROM duplicate_paths) FROM files WHERE (is_dir=1 AND size=0) OR (is_dir=0 AND (size>=1073741824 OR (modified < strftime('%s','now','-30 days') AND (category IN ('Installers','Archives') OR lower(path) LIKE '%\\downloads\\%')) OR path IN (SELECT path FROM duplicate_paths) OR (lower(path) LIKE '%\\temp\\%' AND modified < strftime('%s','now','-7 days')))) ORDER BY size DESC,path",crate::db::FIELDS);
    let mut q = c.prepare(&sql).map_err(err)?;
    let it = q
        .query_map([], |r| Ok((crate::db::file_row(r)?, r.get::<_, bool>(9)?)))
        .map_err(err)?;
    let mut out = vec![];
    let mut skipped = 0;
    for f in it {
        let (file, duplicate) = f.map_err(err)?;
        if file.is_dir {
            let p = Path::new(&file.path);
            if safety::clean_path(p, true).is_err()
                || !std::fs::read_dir(p)
                    .map(|mut d| d.next().is_none())
                    .unwrap_or(false)
            {
                continue;
            }
        }
        if skipped < offset {
            skipped += 1;
            continue;
        }
        let temp = safety::user_temp(Path::new(&file.path));
        let reason = if file.is_dir {
            "Empty folder. Review in Explorer."
        } else if duplicate {
            "Compare retained copies in Duplicate Finder"
        } else if temp {
            "Older temporary file"
        } else if file.category == "Installers" {
            "Older installer available for review"
        } else if file.category == "Archives" {
            "Older archive available for review"
        } else if file.size >= 1_073_741_824 {
            "Large file available for review"
        } else {
            "Older download available for review"
        };
        let risk = if safety::protected(Path::new(&file.path), settings) {
            "Protected"
        } else if file.is_dir || duplicate {
            "Manual review"
        } else if temp {
            "Low risk"
        } else {
            "Requires review"
        };
        out.push(Candidate {
            file,
            risk: risk.into(),
            reason: reason.into(),
        });
        if out.len() == 100 {
            break;
        }
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_move_is_reconciled_before_undo() {
        let dir = crate::test_support::tempdir();
        let source = dir.path().join("source.txt");
        let dest = dir.path().join("destination.txt");
        fs::write(&source, b"synthetic recovery fixture").unwrap();
        let db = Db::open(&dir.path().join("journal.sqlite")).unwrap();
        let raw = serde_json::to_string(&stamp(&source).unwrap()).unwrap();
        db.lock().unwrap().execute("INSERT INTO journal(id,timestamp,kind,original,destination,status,source_stamp) VALUES('test',1,'move',?1,?2,'pending',?3)",rusqlite::params![source.to_string_lossy(),dest.to_string_lossy(),raw]).unwrap();
        fs::rename(&source, &dest).unwrap();
        reconcile(&db).unwrap();
        assert!(history(&db, 0).unwrap()[0].undo_eligible);
        undo(&db, "test", &Settings::default()).unwrap();
        assert_eq!(fs::read(source).unwrap(), b"synthetic recovery fixture");
    }
    #[test]
    fn copy_and_undo_and_conflict() {
        let d = crate::test_support::tempdir();
        let src = d.path().join("a.txt");
        let dest = d.path().join("b.txt");
        fs::write(&src, b"hello").unwrap();
        let db = Db::open(&d.path().join("db.sqlite")).unwrap();
        let req = Request {
            source: src.to_string_lossy().into(),
            destination: dest.to_string_lossy().into(),
            kind: "copy".into(),
            retain: None,
        };
        let plan = prepare(vec![req.clone()], &Settings::default()).unwrap();
        let ops = execute(&db, plan, &Settings::default()).unwrap();
        assert!(dest.exists());
        assert!(prepare(vec![req], &Settings::default()).is_err());
        fs::write(&dest, b"changed").unwrap();
        assert!(undo(&db, &ops[0].id, &Settings::default()).is_err());
        assert!(dest.exists());
    }
    #[test]
    fn move_and_undo_without_overwriting() {
        let d = crate::test_support::tempdir();
        let src = d.path().join("original.txt");
        let dest = d.path().join("moved.txt");
        fs::write(&src, b"original").unwrap();
        let db = Db::open(&d.path().join("journal.sqlite")).unwrap();
        let req = Request {
            source: src.to_string_lossy().into(),
            destination: dest.to_string_lossy().into(),
            kind: "move".into(),
            retain: None,
        };
        let ops = execute(
            &db,
            prepare(vec![req], &Settings::default()).unwrap(),
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(ops[0].status, "completed");
        fs::write(&src, b"new file").unwrap();
        assert!(undo(&db, &ops[0].id, &Settings::default()).is_err());
        fs::remove_file(&src).unwrap();
        undo(&db, &ops[0].id, &Settings::default()).unwrap();
        assert_eq!(fs::read(&src).unwrap(), b"original");
    }
}
