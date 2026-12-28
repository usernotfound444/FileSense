use crate::{
    db::{err, file_row, Db, FIELDS},
    model::*,
};
use rusqlite::{params_from_iter, types::Value};
use std::time::{SystemTime, UNIX_EPOCH};

fn like(s: &str) -> String {
    format!(
        "%{}%",
        s.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    )
}
fn number(s: &str) -> Option<i64> {
    let n = s.trim().to_ascii_uppercase();
    for (suffix, mult) in [
        ("GB", 1_073_741_824.0),
        ("MB", 1_048_576.0),
        ("KB", 1024.0),
        ("B", 1.0),
    ] {
        if let Some(v) = n.strip_suffix(suffix) {
            return v
                .parse::<f64>()
                .ok()
                .filter(|x| x.is_finite() && *x >= 0.0)
                .map(|x| (x * mult) as i64);
        }
    }
    n.parse().ok()
}
pub fn search(
    db: &Db,
    query: &str,
    offset: usize,
    limit: usize,
    sort: &str,
) -> Result<Vec<FileRow>> {
    let mut where_parts = vec!["1=1".to_string()];
    let mut args: Vec<Value> = vec![];
    for term in query.split_whitespace().take(20) {
        let (key, val) = term.split_once(':').unwrap_or(("name", term));
        let col = match key {
            "name" => "name",
            "ext" => "ext",
            "path" => "path",
            "type" | "category" => "category",
            _ => "",
        };
        if !col.is_empty() {
            if col == "name" && val.chars().count() >= 3 {
                where_parts
                    .push("rowid IN (SELECT rowid FROM files_fts WHERE files_fts MATCH ?)".into());
                args.push(Value::Text(format!(
                    "{col} : \"{}\"",
                    val.replace('"', "\"\"")
                )));
            }
            where_parts.push(format!("{col} LIKE ? ESCAPE '\\'"));
            args.push(Value::Text(like(val)));
            continue;
        }
        if key == "size" {
            let (op, v) = if let Some(v) = val.strip_prefix('>') {
                (">", v)
            } else if let Some(v) = val.strip_prefix('<') {
                ("<", v)
            } else {
                ("=", val)
            };
            let n = number(v).ok_or("Invalid size. Use a number or a value such as 1GB.")?;
            where_parts.push(format!("size {op} ?"));
            args.push(Value::Integer(n));
        } else if key == "modified" || key == "created" {
            let col = if key == "modified" {
                "modified"
            } else {
                "created"
            };
            let seconds = match val {
                "today" => 86400,
                "week" => 604800,
                "month" => 2592000,
                _ => return Err("Use today, week or month for dates".into()),
            };
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            let cutoff = if val == "today" {
                now - now % 86400
            } else {
                now - seconds
            };
            where_parts.push(format!("{col} >= ?"));
            args.push(Value::Integer(cutoff));
        } else {
            return Err(format!("Unknown search filter: {key}"));
        }
    }
    let order = match sort {
        "size" => "size DESC",
        "modified" => "modified DESC",
        "type" => "ext ASC",
        "name" => "name COLLATE NOCASE ASC",
        _ => "name COLLATE NOCASE ASC",
    };
    let sql = format!(
        "SELECT {FIELDS} FROM files WHERE {} ORDER BY {order},path LIMIT ? OFFSET ?",
        where_parts.join(" AND ")
    );
    args.push(Value::Integer(limit.min(500) as i64));
    args.push(Value::Integer(offset as i64));
    let c = db.lock()?;
    let mut q = c.prepare(&sql).map_err(err)?;
    let rows = q.query_map(params_from_iter(args), file_row).map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}
pub fn children(db: &Db, folder: &str, sort: &str) -> Result<Vec<FileRow>> {
    let c = db.lock()?;
    let order = match sort {
        "size" => "size DESC",
        "modified" => "modified DESC",
        "type" => "ext ASC",
        _ => "name COLLATE NOCASE ASC",
    };
    let prefix = format!("{}\\", folder.trim_end_matches(['\\', '/']));
    let sql=format!("SELECT {FIELDS} FROM files WHERE path LIKE ?1 ESCAPE '\\' AND instr(substr(path,?2),'\\')=0 AND path<>?3 ORDER BY {order} LIMIT 500");
    let pattern = format!(
        "{}%",
        prefix
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let mut q = c.prepare(&sql).map_err(err)?;
    let rows = q
        .query_map(
            rusqlite::params![pattern, prefix.chars().count() + 1, folder],
            file_row,
        )
        .map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}
#[derive(Clone, serde::Serialize)]
pub struct Count {
    pub category: String,
    pub size: u64,
    pub count: u64,
}
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub indexed: u64,
    pub bytes: u64,
    pub allocated_estimate: u64,
    pub duplicate_count: u64,
    pub reclaimable: u64,
    pub categories: Vec<Count>,
    pub recent: Vec<FileRow>,
    pub largest: Vec<FileRow>,
}
pub fn overview(db: &Db) -> Result<Overview> {
    let c = db.lock()?;
    let (indexed, bytes): (u64, u64) = c
        .query_row(
            "SELECT count(*),coalesce(sum(size),0) FROM files WHERE is_dir=0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    let allocated_estimate: u64 = c
        .query_row(
            "SELECT coalesce(sum(coalesce(allocated,size)),0) FROM files WHERE is_dir=0",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let (dups,reclaim):(u64,u64)=c.query_row("SELECT coalesce(sum(n-1),0),coalesce(sum((n-1)*size),0) FROM (SELECT count(*) n,max(f.size) size FROM hashes h JOIN files f ON f.path=h.path GROUP BY h.hash HAVING count(*)>1)",[],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?;
    let mut q=c.prepare("SELECT category,sum(size),count(*) FROM files WHERE is_dir=0 GROUP BY category ORDER BY sum(size) DESC").map_err(err)?;
    let categories = q
        .query_map([], |r| {
            Ok(Count {
                category: r.get(0)?,
                size: r.get(1)?,
                count: r.get(2)?,
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    let get = |order: &str| -> Result<Vec<FileRow>> {
        let mut q = c
            .prepare(&format!(
                "SELECT {FIELDS} FROM files WHERE is_dir=0 ORDER BY {order} DESC LIMIT 10"
            ))
            .map_err(err)?;
        let it = q.query_map([], file_row).map_err(err)?;
        it.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    };
    Ok(Overview {
        indexed,
        bytes,
        allocated_estimate,
        duplicate_count: dups,
        reclaimable: reclaim,
        categories,
        recent: get("modified")?,
        largest: get("size")?,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes() {
        assert_eq!(number("1GB"), Some(1_073_741_824));
        assert_eq!(number("bad"), None);
    }
    #[test]
    fn indexed_search_and_incremental_updates() {
        let d = crate::test_support::tempdir();
        let db = Db::open(&d.path().join("index.sqlite")).unwrap();
        let root = d.path().to_string_lossy().into_owned();
        let file = FileRow {
            path: d
                .path()
                .join("assignment.pdf")
                .to_string_lossy()
                .into_owned(),
            name: "assignment.pdf".into(),
            ext: "pdf".into(),
            category: "PDFs".into(),
            size: 2048,
            modified: 1,
            created: 1,
            is_dir: false,
            allocated: None,
        };
        db.live_file(&file, &root).unwrap();
        assert_eq!(
            search(&db, "name:sign ext:pdf size:>1KB", 0, 100, "name")
                .unwrap()
                .len(),
            1
        );
        assert!(search(&db, "type:Images", 0, 100, "name")
            .unwrap()
            .is_empty());
        db.remove_live(std::path::Path::new(&file.path), d.path())
            .unwrap();
        assert!(search(&db, "assignment", 0, 100, "name")
            .unwrap()
            .is_empty());
    }
}
