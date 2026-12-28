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
        CREATE TABLE IF NOT EXISTS hashes(path TEXT PRIMARY KEY, hash TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS scan_roots(path TEXT PRIMARY KEY);
        CREATE INDEX IF NOT EXISTS hashes_hash ON hashes(hash);
        CREATE TABLE IF NOT EXISTS prefs(key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS journal(id TEXT PRIMARY KEY, timestamp INTEGER NOT NULL, kind TEXT NOT NULL, original TEXT NOT NULL, destination TEXT NOT NULL, status TEXT NOT NULL, error TEXT, identity TEXT);
        CREATE TABLE IF NOT EXISTS rules(id TEXT PRIMARY KEY, data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS proposals(id TEXT PRIMARY KEY, data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS scan_health(path TEXT PRIMARY KEY, status TEXT NOT NULL, detail TEXT NOT NULL, mode TEXT NOT NULL DEFAULT 'deep');
        ").map_err(err)?;
        let source_stamp:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('journal') WHERE name='source_stamp')",[],|r|r.get(0)).map_err(err)?;
        if !source_stamp {
            c.execute("ALTER TABLE journal ADD COLUMN source_stamp TEXT", [])
                .map_err(err)?;
        }
        c.execute("UPDATE scan_health SET status='stale', detail='Previous scan was interrupted' WHERE status='scanning'", []).map_err(err)?;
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
        let version: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(err)?;
        if version < 2 {
            if path.exists() {
                let required = std::fs::metadata(path)
                    .map_err(err)?
                    .len()
                    .saturating_mul(2)
                    .saturating_add(64 * 1024 * 1024);
                if crate::safety::free_space(path.parent().ok_or("Database has no parent")?)?
                    < required
                {
                    return Err("Insufficient space to upgrade the search index. Free disk space and restart.".into());
                }
            }
            c.execute_batch("BEGIN IMMEDIATE;
                DROP TRIGGER IF EXISTS files_ai; DROP TRIGGER IF EXISTS files_ad; DROP TRIGGER IF EXISTS files_au;
                DROP INDEX IF EXISTS files_root;
                DROP TABLE IF EXISTS files_fts;
                CREATE VIRTUAL TABLE files_fts USING fts5(name,content='files',content_rowid='rowid',tokenize='trigram');
                INSERT INTO files_fts(files_fts) VALUES('rebuild');
                PRAGMA user_version=2; COMMIT;").map_err(err)?;
            c.execute("INSERT OR IGNORE INTO scan_health(path,status,detail,mode) SELECT path,'stale','Legacy index needs a refresh','deep' FROM scan_roots",[]).map_err(err)?;
        }
        c.execute("UPDATE scan_health SET status='stale',detail='Changes while FileSense was closed require an incremental refresh' WHERE status='current'",[]).map_err(err)?;
        let has_fts: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='files_fts')",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        c.execute_batch("PRAGMA recursive_triggers=ON;
        CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(name,content='files',content_rowid='rowid',tokenize='trigram');
        CREATE TRIGGER IF NOT EXISTS files_ai AFTER INSERT ON files BEGIN INSERT INTO files_fts(rowid,name) VALUES(new.rowid,new.name); END;
        CREATE TRIGGER IF NOT EXISTS files_ad AFTER DELETE ON files BEGIN INSERT INTO files_fts(files_fts,rowid,name) VALUES('delete',old.rowid,old.name); DELETE FROM hashes WHERE path=old.path; END;
        CREATE TRIGGER IF NOT EXISTS files_au AFTER UPDATE OF name ON files WHEN old.name<>new.name BEGIN INSERT INTO files_fts(files_fts,rowid,name) VALUES('delete',old.rowid,old.name); INSERT INTO files_fts(rowid,name) VALUES(new.rowid,new.name); END;
        CREATE TRIGGER IF NOT EXISTS files_hash_update AFTER UPDATE OF size,modified ON files WHEN old.size<>new.size OR old.modified<>new.modified BEGIN DELETE FROM hashes WHERE path=new.path; END;
        CREATE INDEX IF NOT EXISTS files_modified ON files(modified DESC) WHERE is_dir=0;
        PRAGMA wal_autocheckpoint=2000; PRAGMA journal_size_limit=67108864;").map_err(err)?;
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
                    "INSERT INTO files(path,name,ext,category,size,modified,created,is_dir,root,generation,allocated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) ON CONFLICT(path) DO UPDATE SET name=excluded.name,ext=excluded.ext,category=excluded.category,size=excluded.size,modified=excluded.modified,created=excluded.created,is_dir=excluded.is_dir,root=excluded.root,generation=excluded.generation,allocated=excluded.allocated",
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
    pub fn begin_scan(&self, root: &str, mode: &str) -> Result<()> {
        self.lock()?.execute("INSERT INTO scan_health(path,status,detail,mode) VALUES(?1,'scanning','Scan in progress',?2) ON CONFLICT(path) DO UPDATE SET status='scanning',detail='Scan in progress',mode=excluded.mode", params![root,mode]).map_err(err)?;
        Ok(())
    }
    pub fn mark_stale(&self, root: &str, detail: &str) -> Result<()> {
        self.lock()?.execute("INSERT INTO scan_health(path,status,detail) VALUES(?1,'stale',?2) ON CONFLICT(path) DO UPDATE SET status='stale',detail=excluded.detail", params![root,detail]).map_err(err)?;
        Ok(())
    }
    pub fn register_partial(&self, root: &str, mode: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute("INSERT OR IGNORE INTO scan_roots VALUES(?1)", [root])
            .map_err(err)?;
        c.execute("INSERT INTO scan_health(path,status,detail,mode) VALUES(?1,'stale','Some locations were inaccessible',?2) ON CONFLICT(path) DO UPDATE SET status='stale',detail=excluded.detail,mode=excluded.mode",params![root,mode]).map_err(err)?;
        Ok(())
    }
    pub fn set_current(&self, root: &str) -> Result<()> {
        self.lock()?
            .execute(
                "UPDATE scan_health SET status='current',detail='Monitoring active' WHERE path=?1",
                [root],
            )
            .map_err(err)?;
        Ok(())
    }
    pub fn mode(&self, root: &str) -> Result<String> {
        self.lock()?
            .query_row("SELECT mode FROM scan_health WHERE path=?1", [root], |r| {
                r.get(0)
            })
            .optional()
            .map(|v| v.unwrap_or_else(|| "deep".into()))
            .map_err(err)
    }
    pub fn health(&self) -> Result<Vec<Health>> {
        let c = self.lock()?;
        let mut q = c
            .prepare("SELECT path,status,detail,mode FROM scan_health ORDER BY path")
            .map_err(err)?;
        let rows = q
            .query_map([], |r| {
                Ok(Health {
                    path: r.get(0)?,
                    status: r.get(1)?,
                    detail: r.get(2)?,
                    mode: r.get(3)?,
                })
            })
            .map_err(err)?;
        rows.collect::<rusqlite::Result<_>>().map_err(err)
    }
    pub fn storage(&self, path: &Path, maintain: bool) -> Result<Storage> {
        let c = self.lock()?;
        let integrity: String = if maintain {
            c.query_row("PRAGMA quick_check", [], |r| r.get(0))
                .map_err(err)?
        } else {
            "Not checked".into()
        };
        if maintain {
            if integrity != "ok" {
                return Err(format!("Database integrity check failed: {integrity}"));
            }
            c.execute_batch("PRAGMA optimize; PRAGMA wal_checkpoint(TRUNCATE);")
                .map_err(err)?;
        }
        let length = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let suffix = |s: &str| {
            let mut p = path.as_os_str().to_os_string();
            p.push(s);
            std::path::PathBuf::from(p)
        };
        Ok(Storage {
            path: path.to_string_lossy().into_owned(),
            database_bytes: length(path),
            wal_bytes: length(&suffix("-wal")),
            shared_bytes: length(&suffix("-shm")),
            integrity,
        })
    }
    pub fn path(&self) -> Result<std::path::PathBuf> {
        self.lock()?
            .query_row(
                "SELECT file FROM pragma_database_list WHERE name='main'",
                [],
                |r| r.get::<_, String>(0),
            )
            .map(std::path::PathBuf::from)
            .map_err(err)
    }
    pub fn compact(&self) -> Result<()> {
        let path = self.path()?;
        let required = std::fs::metadata(&path)
            .map_err(err)?
            .len()
            .saturating_mul(2)
            .saturating_add(64 * 1024 * 1024);
        if crate::safety::free_space(path.parent().ok_or("Database has no parent")?)? < required {
            return Err("Insufficient free space for compaction".into());
        }
        let c = self.lock()?;
        let check: String = c
            .query_row("PRAGMA quick_check", [], |r| r.get(0))
            .map_err(err)?;
        if check != "ok" {
            return Err(format!("Database integrity check failed: {check}"));
        }
        c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA optimize;")
            .map_err(err)
    }
    pub fn migrate(&self, folder: &Path, pointer: &Path) -> Result<std::path::PathBuf> {
        let dest = folder.join(format!("filesense-{}.sqlite3", uuid::Uuid::new_v4()));
        let mut c = self.lock()?;
        let source: String = c
            .query_row(
                "SELECT file FROM pragma_database_list WHERE name='main'",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        let required = std::fs::metadata(source)
            .map_err(err)?
            .len()
            .saturating_mul(2)
            .saturating_add(64 * 1024 * 1024);
        if crate::safety::free_space(folder)? < required {
            return Err("Insufficient free space for index migration".into());
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .map_err(err)?;
        c.execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])
            .map_err(err)?;
        let new = Connection::open(&dest).map_err(err)?;
        let check: String = new
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(err)?;
        if check != "ok" {
            return Err(format!("Migrated database failed integrity check: {check}"));
        }
        new.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA wal_autocheckpoint=2000; PRAGMA journal_size_limit=67108864;").map_err(err)?;
        crate::safety::write_pointer(pointer, &dest)?;
        drop(std::mem::replace(&mut *c, new));
        Ok(dest)
    }
    pub fn folder_size(&self, path: &str) -> Result<Option<i64>> {
        self.lock()?
            .query_row(
                "SELECT size FROM files WHERE path=?1 AND is_dir=1",
                [path],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)
    }
    pub fn finish_scope(
        &self,
        root: &str,
        owner: &str,
        generation: &str,
        register: bool,
        mode: &str,
        old_size: Option<i64>,
    ) -> Result<()> {
        let prefix = format!("{}\\", root.trim_end_matches(['\\', '/']));
        let c = self.lock()?;
        c.execute("DELETE FROM files WHERE (lower(path)=lower(?1) OR lower(substr(path,1,length(?2)))=lower(?2)) AND generation<>?3", params![root,prefix,generation]).map_err(err)?;
        if register {
            c.execute(
                "DELETE FROM scan_roots WHERE lower(substr(path,1,length(?1)))=lower(?1)",
                [&prefix],
            )
            .map_err(err)?;
            c.execute(
                "DELETE FROM scan_health WHERE lower(substr(path,1,length(?1)))=lower(?1)",
                [&prefix],
            )
            .map_err(err)?;
            c.execute("INSERT OR IGNORE INTO scan_roots VALUES(?1)", [owner])
                .map_err(err)?;
        } else {
            let new_size: i64 = c
                .query_row(
                    "SELECT size FROM files WHERE path=?1 AND is_dir=1",
                    [root],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let delta = new_size - old_size.unwrap_or(0);
            for p in Path::new(root).ancestors().skip(1) {
                c.execute(
                    "UPDATE files SET size=max(0,size+?1) WHERE path=?2 AND is_dir=1",
                    params![delta, p.to_string_lossy()],
                )
                .map_err(err)?;
                if p == Path::new(owner) {
                    break;
                }
            }
            c.execute("DELETE FROM scan_health WHERE path=?1", [root])
                .map_err(err)?;
            return Ok(());
        }
        c.execute("INSERT INTO scan_health(path,status,detail,mode) VALUES(?1,'current','Scan completed',?2) ON CONFLICT(path) DO UPDATE SET status='current',detail='Scan completed',mode=excluded.mode", params![root,mode]).map_err(err)?;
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
            "INSERT INTO files(path,name,ext,category,size,modified,created,is_dir,root,generation,allocated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'live',?10) ON CONFLICT(path) DO UPDATE SET name=excluded.name,ext=excluded.ext,category=excluded.category,size=excluded.size,modified=excluded.modified,created=excluded.created,is_dir=excluded.is_dir,root=excluded.root,generation='live',allocated=excluded.allocated",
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
    #[test]
    fn upgrade_preserves_rows_and_invalidates_changed_hashes() {
        let dir = crate::test_support::tempdir();
        let path = dir.path().join("index.sqlite");
        let db = Db::open(&path).unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let mut f = FileRow {
            path: dir
                .path()
                .join("example.txt")
                .to_string_lossy()
                .into_owned(),
            name: "example.txt".into(),
            ext: "txt".into(),
            category: "Documents".into(),
            size: 10,
            modified: 1,
            created: 1,
            is_dir: false,
            allocated: None,
        };
        db.batch(&[f.clone()], &root, "old").unwrap();
        db.lock()
            .unwrap()
            .execute("INSERT INTO hashes VALUES(?1,'hash')", [&f.path])
            .unwrap();
        db.lock()
            .unwrap()
            .execute_batch("PRAGMA user_version=1")
            .unwrap();
        drop(db);
        let db = Db::open(&path).unwrap();
        assert_eq!(
            crate::search::search(&db, "example", 0, 10, "name")
                .unwrap()
                .len(),
            1
        );
        db.batch(&[f.clone()], &root, "new").unwrap();
        let count = || {
            db.lock()
                .unwrap()
                .query_row("SELECT count(*) FROM hashes", [], |r| r.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(count(), 1);
        f.modified = 2;
        db.batch(&[f], &root, "newer").unwrap();
        assert_eq!(count(), 0);
    }
    #[test]
    fn migration_preserves_original_and_switches_connection() {
        let dir = crate::test_support::tempdir();
        let path = dir.path().join("index.sqlite");
        let db = Db::open(&path).unwrap();
        let settings = Settings {
            theme: "light".into(),
            ..Default::default()
        };
        db.save_settings(&settings).unwrap();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        let moved = db
            .migrate(&target, &dir.path().join("index-location.json"))
            .unwrap();
        assert!(path.exists() && moved.exists());
        assert_eq!(db.settings().unwrap().theme, "light");
        assert_eq!(crate::safety::index_location(dir.path()).unwrap(), moved);
    }
    #[test]
    fn corrupt_database_is_preserved() {
        let dir = crate::test_support::tempdir();
        let path = dir.path().join("broken.sqlite");
        std::fs::write(&path, b"not a database").unwrap();
        assert!(Db::open(&path).is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"not a database");
    }
}
