use crate::model::*;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::{path::Path, sync::{Arc, Mutex, MutexGuard}};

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
        CREATE INDEX IF NOT EXISTS hashes_hash ON hashes(hash);
        CREATE TABLE IF NOT EXISTS prefs(key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS journal(id TEXT PRIMARY KEY, timestamp INTEGER NOT NULL, kind TEXT NOT NULL, original TEXT NOT NULL, destination TEXT NOT NULL, status TEXT NOT NULL, error TEXT, identity TEXT);
        CREATE TABLE IF NOT EXISTS rules(id TEXT PRIMARY KEY, data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS proposals(id TEXT PRIMARY KEY, data TEXT NOT NULL);
        UPDATE journal SET status='interrupted', error='Application stopped before operation completed' WHERE status='pending';").map_err(err)?;
        Ok(Self(Arc::new(Mutex::new(c))))
    }
    pub fn lock(&self) -> Result<MutexGuard<'_, Connection>> { self.0.lock().map_err(|_| "Database lock failed".into()) }
    pub fn settings(&self) -> Result<Settings> {
        let c = self.lock()?;
        let v: Option<String> = c.query_row("SELECT value FROM prefs WHERE key='settings'", [], |r| r.get(0)).optional().map_err(err)?;
        v.map(|s| serde_json::from_str(&s).map_err(err)).unwrap_or_else(|| Ok(Settings::default()))
    }
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.lock()?.execute("INSERT OR REPLACE INTO prefs VALUES('settings',?1)", [serde_json::to_string(s).map_err(err)?]).map_err(err)?; Ok(())
    }
    pub fn batch(&self, rows: &[FileRow], root: &str, generation: &str) -> Result<()> {
        let mut c = self.lock()?;
        let tx = c.transaction().map_err(err)?;
        {
            let mut q = tx.prepare_cached("INSERT OR REPLACE INTO files VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)").map_err(err)?;
            for f in rows { q.execute(params![f.path,f.name,f.ext,f.category,f.size as i64,f.modified,f.created,f.is_dir,root,generation]).map_err(err)?; }
        }
        tx.commit().map_err(err)
    }
    pub fn finish_scan(&self, root: &str, generation: &str) -> Result<()> {
        self.lock()?.execute("DELETE FROM files WHERE root=?1 AND generation<>?2", params![root,generation]).map_err(err)?; Ok(())
    }
}
pub fn err(e: impl std::fmt::Display) -> String { e.to_string() }
pub fn file_row(r: &Row<'_>) -> rusqlite::Result<FileRow> {
    Ok(FileRow { path:r.get(0)?,name:r.get(1)?,ext:r.get(2)?,category:r.get(3)?,size:r.get::<_,i64>(4)?.max(0) as u64,modified:r.get(5)?,created:r.get(6)?,is_dir:r.get(7)? })
}
pub const FIELDS: &str = "path,name,ext,category,size,modified,created,is_dir";

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn settings_persist() {
        let dir = tempfile::tempdir().unwrap(); let p=dir.path().join("test.db");
        let db=Db::open(&p).unwrap(); let s=Settings { theme:"light".into(), ..Default::default() };
        db.save_settings(&s).unwrap(); drop(db); assert_eq!(Db::open(&p).unwrap().settings().unwrap().theme,"light");
    }
}

