use crate::{
    db::{err, Db},
    model::*,
    operations::{self, Request},
    organizer, safety,
};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::OptionalExtension;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

pub fn rules(db: &Db) -> Result<Vec<Rule>> {
    let c = db.lock()?;
    let mut q = c
        .prepare("SELECT data FROM rules ORDER BY id")
        .map_err(err)?;
    let it = q.query_map([], |r| r.get::<_, String>(0)).map_err(err)?;
    let mut out = vec![];
    for row in it {
        out.push(serde_json::from_str(&row.map_err(err)?).map_err(err)?);
    }
    Ok(out)
}
fn inside(a: &Path, b: &Path) -> bool {
    let x = a.to_string_lossy().to_lowercase();
    let y = b
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_lowercase();
    x == y || x.starts_with(&(y + "\\"))
}
pub fn validate(rule: &Rule, others: &[Rule], settings: &Settings) -> Result<()> {
    if rule.name.trim().is_empty() {
        return Err("Rule name is required".into());
    }
    if !matches!(rule.action.as_str(), "move" | "copy")
        || !matches!(rule.trigger.as_str(), "created" | "createdOrModified")
    {
        return Err("Invalid automation action or trigger".into());
    }
    let source = safety::clean_path(Path::new(&rule.source), true)?;
    let dest = safety::clean_path(Path::new(&rule.destination), true)?;
    if !source.is_dir() || !dest.is_dir() {
        return Err("Rule folders must exist".into());
    }
    safety::fixed_local(&source)?;
    safety::fixed_local(&dest)?;
    if safety::protected(&source, settings) || safety::protected(&dest, settings) {
        return Err("Protected folders cannot be automated".into());
    }
    if inside(&dest, &source) || inside(&source, &dest) {
        return Err("Watch and destination folders must be separate".into());
    }
    for r in others
        .iter()
        .filter(|r| r.id != rule.id && r.enabled && rule.enabled)
    {
        if inside(&dest, Path::new(&r.source)) || inside(Path::new(&r.destination), &source) {
            return Err("Rules would create an automation loop".into());
        }
    }
    Ok(())
}
pub fn save(db: &Db, mut rule: Rule, activate: bool, settings: &Settings) -> Result<Rule> {
    let existing = rules(db)?;
    if rule.id.is_empty() || !existing.iter().any(|r| r.id == rule.id) {
        rule.id = uuid::Uuid::new_v4().to_string();
        rule.preview = true;
    } else if !activate {
        rule.preview = true;
    }
    if !matches!(rule.conflict.as_str(), "skip" | "rename" | "both" | "ask") {
        return Err("Invalid conflict policy".into());
    }
    rule.source = safety::clean_path(Path::new(&rule.source), true)?
        .to_string_lossy()
        .into_owned();
    rule.destination = safety::clean_path(Path::new(&rule.destination), true)?
        .to_string_lossy()
        .into_owned();
    validate(&rule, &existing, settings)?;
    db.lock()?
        .execute(
            "INSERT OR REPLACE INTO rules VALUES(?1,?2)",
            rusqlite::params![rule.id, serde_json::to_string(&rule).map_err(err)?],
        )
        .map_err(err)?;
    Ok(rule)
}
pub fn pending(db: &Db) -> Result<Vec<Request>> {
    let c = db.lock()?;
    let mut q = c
        .prepare("SELECT data FROM proposals ORDER BY id LIMIT 500")
        .map_err(err)?;
    let it = q.query_map([], |r| r.get::<_, String>(0)).map_err(err)?;
    let mut out = vec![];
    for v in it {
        out.push(serde_json::from_str(&v.map_err(err)?).map_err(err)?);
    }
    Ok(out)
}
pub fn clear_pending(db: &Db, source: &str) -> Result<()> {
    let c = db.lock()?;
    let data: Option<String> = c
        .query_row("SELECT data FROM proposals WHERE id=?1", [source], |r| {
            r.get(0)
        })
        .optional()
        .map_err(err)?;
    if data.is_some() {
        c.execute("DELETE FROM proposals WHERE id=?1", [source])
            .map_err(err)?;
    }
    Ok(())
}
pub fn start(
    db: Db,
    settings: Settings,
    stop: Arc<AtomicBool>,
    operation_lock: Arc<Mutex<()>>,
    emit: impl Fn(String) + Send + 'static,
) {
    std::thread::spawn(move || {
        if !settings.automation_enabled {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1024);
        let overflow = Arc::new(AtomicBool::new(false));
        let callback_overflow = overflow.clone();
        let mut watcher: RecommendedWatcher = match notify::recommended_watcher(move |r| {
            if tx.try_send(r).is_err() {
                callback_overflow.store(true, Ordering::Relaxed);
            }
        }) {
            Ok(w) => w,
            Err(e) => {
                emit(format!("Monitoring failed: {e}"));
                return;
            }
        };
        let rules = match rules(&db) {
            Ok(r) => r,
            Err(e) => {
                emit(e);
                return;
            }
        };
        for rule in rules.iter().filter(|r| r.enabled) {
            if let Err(e) = validate(rule, &rules, &settings) {
                emit(format!("{}: {e}", rule.name));
                continue;
            }
            if let Err(e) = watcher.watch(Path::new(&rule.source), RecursiveMode::NonRecursive) {
                emit(format!("{}: {e}", rule.name));
            }
        }
        let mut waiting: HashMap<PathBuf, (Instant, u64, i64, bool)> = HashMap::new();
        while !stop.load(Ordering::Relaxed) {
            if overflow.load(Ordering::Relaxed) || waiting.len() > 4096 {
                emit("Automation monitoring stopped after an event overflow. Toggle monitoring to restart and review missed files.".into());
                return;
            }
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(Ok(event))
                    if matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) =>
                {
                    let created = matches!(
                        event.kind,
                        EventKind::Create(_)
                            | EventKind::Modify(notify::event::ModifyKind::Name(_))
                    );
                    for p in event.paths {
                        if let Ok(m) = std::fs::symlink_metadata(&p) {
                            if m.is_file()
                                && !safety::redirected(&m)
                                && !p.to_string_lossy().to_lowercase().ends_with(".crdownload")
                                && !p.to_string_lossy().to_lowercase().ends_with(".part")
                            {
                                let created =
                                    created || waiting.get(&p).map(|v| v.3).unwrap_or(false);
                                waiting.insert(
                                    p,
                                    (Instant::now(), m.len(), timestamp(m.modified()), created),
                                );
                            }
                        }
                    }
                }
                Ok(Err(e)) => emit(format!("Monitor error: {e}")),
                _ => (),
            }
            let ready: Vec<_> = waiting
                .iter()
                .filter(|(_, v)| v.0.elapsed() > Duration::from_secs(3))
                .map(|(p, _)| p.clone())
                .collect();
            for p in ready {
                let Some((_, len, mtime, created)) = waiting.remove(&p) else {
                    continue;
                };
                let Ok(m) = std::fs::symlink_metadata(&p) else {
                    continue;
                };
                if m.len() != len || timestamp(m.modified()) != mtime {
                    waiting.insert(
                        p,
                        (Instant::now(), m.len(), timestamp(m.modified()), created),
                    );
                    continue;
                }
                for r in rules.iter().filter(|r| {
                    r.enabled
                        && p.parent()
                            .map(|x| {
                                x.to_string_lossy().to_lowercase()
                                    == r.source.trim_end_matches(['\\', '/']).to_lowercase()
                            })
                            .unwrap_or(false)
                }) {
                    if r.trigger == "created" && !created {
                        continue;
                    }
                    if !r.extension.is_empty()
                        && p.extension()
                            .and_then(|x| x.to_str())
                            .unwrap_or("")
                            .to_lowercase()
                            != r.extension.trim_start_matches('.').to_lowercase()
                    {
                        continue;
                    }
                    let request = match organizer::single(
                        &p,
                        Path::new(&r.destination),
                        &r.action,
                        &r.conflict,
                        &settings,
                    ) {
                        Ok(v) => v,
                        Err(e) => {
                            emit(format!("Automation skipped: {e}"));
                            None
                        }
                    };
                    if let Some(req) = request {
                        if r.preview {
                            let key = req.source.clone();
                            match serde_json::to_string(&req).map_err(err).and_then(|data| {
                                db.lock()?
                                    .execute(
                                        "INSERT OR REPLACE INTO proposals VALUES(?1,?2)",
                                        rusqlite::params![key, data],
                                    )
                                    .map_err(err)
                                    .map(|_| ())
                            }) {
                                Ok(()) => emit(format!("Preview ready for {}", p.display())),
                                Err(e) => emit(e),
                            }
                        } else {
                            let _guard = match operation_lock.lock() {
                                Ok(g) => g,
                                Err(_) => {
                                    emit(
                                        "Automation stopped because the operation lock failed."
                                            .into(),
                                    );
                                    return;
                                }
                            };
                            if stop.load(Ordering::Relaxed) {
                                return;
                            }
                            match operations::prepare(vec![req], &settings)
                                .and_then(|plan| operations::execute(&db, plan, &settings))
                            {
                                Ok(ops) => {
                                    for op in ops {
                                        if op.status != "completed" {
                                            emit(
                                                op.error
                                                    .unwrap_or_else(|| "Automation failed".into()),
                                            );
                                        } else {
                                            emit(format!("Organized {}", op.original));
                                        }
                                    }
                                }
                                Err(e) => emit(format!("Automation skipped: {e}")),
                            }
                        }
                    }
                    break;
                }
            }
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_loops() {
        let d = crate::test_support::tempdir();
        let a = d.path().join("a");
        let b = d.path().join("b");
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let r = Rule {
            id: "1".into(),
            name: "a".into(),
            source: a.to_string_lossy().into(),
            destination: b.to_string_lossy().into(),
            extension: "pdf".into(),
            enabled: true,
            preview: true,
            conflict: "skip".into(),
            action: "move".into(),
            trigger: "created".into(),
        };
        let reverse = Rule {
            id: "2".into(),
            source: r.destination.clone(),
            destination: r.source.clone(),
            ..r.clone()
        };
        assert!(validate(&reverse, &[r], &Settings::default()).is_err());
    }
}
