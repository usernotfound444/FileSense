use crate::{model::*,operations::Request,safety,db::err};
use std::{fs,path::{Path,PathBuf}};
#[derive(serde::Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Options {
    pub source:String,pub destination:String,pub kind:String,pub grouping:String,pub extension:String,
    pub min_size:u64,pub older_days:u64,pub pattern:String,pub conflict:String,
}
fn unique(path:&Path, reserved:&std::collections::HashSet<String>) -> Result<PathBuf> {
    let stem=path.file_stem().and_then(|x|x.to_str()).unwrap_or("file");
    let ext=path.extension().and_then(|x|x.to_str()).map(|s|format!(".{s}")).unwrap_or_default();
    let parent=path.parent().ok_or("Invalid destination")?;
    for i in 1..10000 {
        let p=parent.join(format!("{stem} ({i}){ext}"));
        if !p.exists() && !reserved.contains(&p.to_string_lossy().to_lowercase()) {return Ok(p);}
    } Err("No available filename found".into())
}
pub fn propose(o:Options,settings:&Settings) -> Result<Vec<Request>> {
    if !matches!(o.kind.as_str(),"move"|"copy") {return Err("Choose move or copy".into());}
    let source=safety::clean_path(Path::new(&o.source),true)?;
    let dest=safety::clean_path(Path::new(&o.destination),true)?;
    if !source.is_dir() || !dest.is_dir() {return Err("Source and destination must be existing folders".into());}
    if source==dest {return Err("Choose a different destination folder".into());}
    safety::fixed_local(&source)?; safety::fixed_local(&dest)?;
    let mut reserved=std::collections::HashSet::new();let mut out=vec![];
    for entry in fs::read_dir(&source).map_err(err)? {
        let entry=entry.map_err(err)?;let p=entry.path();
        let meta=fs::symlink_metadata(&p).map_err(err)?;
        if !meta.is_file() || safety::redirected(&meta) || safety::protected(&p,settings) {continue;}
        let ext=p.extension().and_then(|x|x.to_str()).unwrap_or("").to_lowercase();
        if !o.extension.is_empty() && ext!=o.extension.trim_start_matches('.').to_lowercase() {continue;}
        if meta.len()<o.min_size || !entry.file_name().to_string_lossy().to_lowercase().contains(&o.pattern.to_lowercase()) {continue;}
        if o.older_days>0 && now()-timestamp(meta.modified()) < (o.older_days.min(36500)*86400) as i64 {continue;}
        let mut target=if o.grouping=="category" {dest.join(category(&p)).join(entry.file_name())} else {dest.join(entry.file_name())};
        let key=target.to_string_lossy().to_lowercase();
        if target.exists() || reserved.contains(&key) {
            match o.conflict.as_str() {
                "skip"=>continue,
                "rename"|"both"=>target=unique(&target,&reserved)?,
                _=>return Err(format!("Conflict requires review: {}",target.display()))
            }
        }
        safety::validate_destination(&target,settings)?;
        reserved.insert(target.to_string_lossy().to_lowercase());
        out.push(Request{source:p.to_string_lossy().into_owned(),destination:target.to_string_lossy().into_owned(),kind:o.kind.clone(),retain:None});
        if out.len()>=500 {break;}
    }
    Ok(out)
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn conflicts_are_not_overwritten() {
        let d=tempfile::tempdir().unwrap();let src=d.path().join("src");let dst=d.path().join("dst");
        fs::create_dir(&src).unwrap();fs::create_dir(&dst).unwrap();
        fs::write(src.join("a.pdf"),b"a").unwrap();fs::write(dst.join("a.pdf"),b"b").unwrap();
        let o=Options{source:src.to_string_lossy().into(),destination:dst.to_string_lossy().into(),kind:"move".into(),grouping:"none".into(),extension:"pdf".into(),min_size:0,older_days:0,pattern:String::new(),conflict:"rename".into()};
        let p=propose(o,&Settings::default()).unwrap();assert_eq!(p.len(),1);assert!(p[0].destination.ends_with("a (1).pdf"));
    }
}

