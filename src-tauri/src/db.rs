use crate::model::*;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);
impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let c = Connection::open(path).map_err(err)?;
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;
        CREATE TABLE IF NOT EXISTS files(path TEXT PRIMARY KEY, name TEXT NOT NULL, ext TEXT NOT NULL, category TEXT NOT NULL, size INTEGER NOT NULL, modified INTEGER NOT NULL, created INTEGER NOT NULL, is_dir INTEGER NOT NULL, root TEXT NOT NULL, generation TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS files_size ON files(size);
        CREATE INDEX IF NOT EXISTS files_category ON files(category);
        CREATE INDEX IF NOT EXISTS files_root ON files(root,generation);
        CREATE TABLE IF NOT EXISTS hashes(path TEXT PRIMARY KEY, hash TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS scan_roots(path TEXT PRIMARY KEY);
        CREATE INDEX IF NOT EXISTS hashes_hash ON hashes(hash);
        CREATE TABLE IF NOT EXISTS prefs(key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS journal(id TEXT PRIMARY KEY, timestamp INTEGER NOT NULL, kind TEXT NOT NULL, original TEXT NOT NULL, destination TEXT NOT NULL, status TEXT NOT NULL, error TEXT, identity TEXT);
        CREATE TABLE IF NOT EXISTS rules(id TEXT PRIMARY KEY, data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS proposals(id TEXT PRIMARY KEY, data TEXT NOT NULL);
        UPDATE journal SET status='interrupted', error='Application stopped before operation completed' WHERE status='pending';").map_err(err)?;
        let has_allocated: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('files') WHERE name='allocated')",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !has_allocated {
            c.execute("ALTER TABLE files ADD COLUMN allocated INTEGER", [])
                .map_err(err)?;
        }
        let has_fts: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='files_fts')",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        c.execute_batch("PRAGMA recursive_triggers=ON;
        CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(name,path,content='files',content_rowid='rowid',tokenize='trigram');
        CREATE TRIGGER IF NOT EXISTS files_ai AFTER INSERT ON files BEGIN INSERT INTO files_fts(rowid,name,path) VALUES(new.rowid,new.name,new.path); END;
        CREATE TRIGGER IF NOT EXISTS files_ad AFTER DELETE ON files BEGIN INSERT INTO files_fts(files_fts,rowid,name,path) VALUES('delete',old.rowid,old.name,old.path); END;
        CREATE TRIGGER IF NOT EXISTS files_au AFTER UPDATE OF name,path ON files BEGIN INSERT INTO files_fts(files_fts,rowid,name,path) VALUES('delete',old.rowid,old.name,old.path); INSERT INTO files_fts(rowid,name,path) VALUES(new.rowid,new.name,new.path); END;").map_err(err)?;
        if !has_fts {
            c.execute("INSERT INTO files_fts(files_fts) VALUES('rebuild')", [])
                .map_err(err)?;
        }
        Ok(Self(Arc::new(Mutex::new(c))))
    }
    pub fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.0.lock().map_err(|_| "Database lock failed".into())
    }
    pub fn settings(&self) -> Result<Settings> {
        let c = self.lock()?;
        let v: Option<String> = c
            .query_row("SELECT value FROM prefs WHERE key='settings'", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        v.map(|s| serde_json::from_str(&s).map_err(err))
            .unwrap_or_else(|| Ok(Settings::default()))
    }
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.lock()?
            .execute(
                "INSERT OR REPLACE INTO prefs VALUES('settings',?1)",
                [serde_json::to_string(s).map_err(err)?],
            )
            .map_err(err)?;
        Ok(())
    }
    pub fn batch(&self, rows: &[FileRow], root: &str, generation: &str) -> Result<()> {
        let mut c = self.lock()?;
        let tx = c.transaction().map_err(err)?;
        {
            let mut q = tx
                .prepare_cached(
                    "INSERT OR REPLACE INTO files(path,name,ext,category,size,modified,created,is_dir,root,generation,allocated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                )
                .map_err(err)?;
            for f in rows {
                q.execute(params![
                    f.path,
                    f.name,
                    f.ext,
                    f.category,
                    f.size as i64,
                    f.modified,
                    f.created,
                    f.is_dir,
                    root,
                    generation,
                    f.allocated.map(|v| v as i64)
                ])
                .map_err(err)?;
            }
        }
        tx.commit().map_err(err)
    }
    pub fn finish_scan(&self, root: &str, generation: &str) -> Result<()> {
        let prefix = format!("{}\\", root.trim_end_matches(['\\', '/']));
        let c = self.lock()?;
        c.execute("DELETE FROM files WHERE (lower(path)=lower(?1) OR lower(substr(path,1,length(?2)))=lower(?2)) AND generation<>?3", params![root,prefix,generation]).map_err(err)?;
        c.execute("INSERT OR IGNORE INTO scan_roots VALUES(?1)", [root])
            .map_err(err)?;
        Ok(())
    }
    pub fn roots(&self) -> Result<Vec<String>> {
        let c = self.lock()?;
        let mut q = c.prepare("SELECT path FROM scan_roots").map_err(err)?;
        let it = q.query_map([], |r| r.get(0)).map_err(err)?;
        it.collect::<rusqlite::Result<_>>().map_err(err)
    }
    pub fn live_file(&self, f: &FileRow, root: &str) -> Result<()> {
        let mut c = self.lock()?;
        let tx = c.transaction().map_err(err)?;
        let old: Option<(u64, bool)> = tx
            .query_row(
                "SELECT size,is_dir FROM files WHERE path=?1",
                [&f.path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?;
        let size = if f.is_dir {
            old.filter(|v| v.1).map(|v| v.0).unwrap_or(0)
        } else {
            f.size
        };
        tx.execute(
            "INSERT OR REPLACE INTO files(path,name,ext,category,size,modified,created,is_dir,root,generation,allocated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'live',?10)",
            params![
                f.path,
                f.name,
                f.ext,
                f.category,
                size as i64,
                f.modified,
                f.created,
                f.is_dir,
                root,
                f.allocated.map(|v|v as i64)
            ],
        )
        .map_err(err)?;
        tx.execute("DELETE FROM hashes WHERE path=?1", [&f.path])
            .map_err(err)?;
        let delta = if f.is_dir {
            0
        } else {
            size as i64 - old.filter(|v| !v.1).map(|v| v.0 as i64).unwrap_or(0)
        };
        if delta != 0 {
            for p in Path::new(&f.path).ancestors().skip(1) {
                tx.execute(
                    "UPDATE files SET size=max(0,size+?1) WHERE path=?2 AND is_dir=1",
                    params![delta, p.to_string_lossy()],
                )
                .map_err(err)?;
                if p == Path::new(root) {
                    break;
                }
            }
        }
        tx.commit().map_err(err)
    }
    pub fn remove_live(&self, path: &Path, root: &Path) -> Result<()> {
        let mut c = self.lock()?;
        let tx = c.transaction().map_err(err)?;
        let p = path.to_string_lossy();
        let prefix = format!("{}\\", p.trim_end_matches(['\\', '/']));
        let size: Option<i64> = tx
            .query_row("SELECT size FROM files WHERE path=?1", [p.as_ref()], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        tx.execute("DELETE FROM hashes WHERE path IN (SELECT path FROM files WHERE path=?1 OR lower(substr(path,1,length(?2)))=lower(?2))",params![p,prefix]).map_err(err)?;
        tx.execute(
            "DELETE FROM files WHERE path=?1 OR lower(substr(path,1,length(?2)))=lower(?2)",
            params![p, prefix],
        )
        .map_err(err)?;
        if let Some(size) = size {
            for a in path.ancestors().skip(1) {
                tx.execute(
                    "UPDATE files SET size=max(0,size-?1) WHERE path=?2 AND is_dir=1",
                    params![size, a.to_string_lossy()],
                )
                .map_err(err)?;
                if a == root {
                    break;
                }
            }
        }
        tx.commit().map_err(err)
    }
}
pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn file_row(r: &Row<'_>) -> rusqlite::Result<FileRow> {
    Ok(FileRow {
        path: r.get(0)?,
        name: r.get(1)?,
        ext: r.get(2)?,
        category: r.get(3)?,
        size: r.get::<_, i64>(4)?.max(0) as u64,
        modified: r.get(5)?,
        created: r.get(6)?,
        is_dir: r.get(7)?,
        allocated: r.get(8)?,
    })
}
pub const FIELDS: &str = "path,name,ext,category,size,modified,created,is_dir,allocated";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_persist() {
        let dir = crate::test_support::tempdir();
        let p = dir.path().join("test.db");
        let db = Db::open(&p).unwrap();
        let s = Settings {
            theme: "light".into(),
            ..Default::default()
        };
        db.save_settings(&s).unwrap();
        drop(db);
        assert_eq!(Db::open(&p).unwrap().settings().unwrap().theme, "light");
    }
}
