use serde::{Deserialize, Serialize};
use std::{path::Path, time::{SystemTime, UNIX_EPOCH}};

pub type Result<T> = std::result::Result<T, String>;
pub fn timestamp(t: std::io::Result<SystemTime>) -> i64 {
    t.ok().and_then(|v| v.duration_since(UNIX_EPOCH).ok()).map(|v| v.as_secs() as i64).unwrap_or(0)
}
pub fn now() -> i64 { timestamp(Ok(SystemTime::now())) }

pub fn category(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => "PDFs",
        "doc"|"docx"|"txt"|"rtf"|"odt"|"md" => "Documents",
        "xls"|"xlsx"|"csv"|"ods" => "Spreadsheets",
        "ppt"|"pptx"|"odp" => "Presentations",
        "jpg"|"jpeg"|"png"|"gif"|"webp"|"bmp"|"tiff"|"svg"|"heic" => "Images",
        "mp4"|"mkv"|"mov"|"avi"|"webm"|"wmv" => "Videos",
        "mp3"|"wav"|"flac"|"aac"|"ogg"|"m4a" => "Audio",
        "zip"|"rar"|"7z"|"tar"|"gz"|"bz2" => "Archives",
        "exe"|"msi"|"msix"|"appx" => "Installers",
        "rs"|"ts"|"tsx"|"js"|"jsx"|"py"|"java"|"c"|"cpp"|"h"|"go"|"cs"|"html"|"css"|"json"|"toml"|"yaml"|"yml" => "Source code",
        "ttf"|"otf"|"woff"|"woff2" => "Fonts",
        "epub"|"mobi"|"azw"|"azw3" => "E-books",
        "iso"|"pak" => "Games",
        _ => "Other",
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRow {
    pub path: String, pub name: String, pub ext: String, pub category: String,
    pub size: u64, pub modified: i64, pub created: i64, pub is_dir: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: String, pub exclusions: Vec<String>, pub protected: Vec<String>,
    pub default_locations: Vec<String>, pub max_workers: usize,
    pub automation_enabled: bool, pub indexing_enabled: bool, pub notifications: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self { theme: "dark".into(), exclusions: vec!["$Recycle.Bin".into(), "System Volume Information".into()],
            protected: vec![], default_locations: vec![], max_workers: 2,
            automation_enabled: false, indexing_enabled: true, notifications: true }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String, pub name: String, pub source: String, pub destination: String,
    pub extension: String, pub enabled: bool, pub preview: bool, pub conflict: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub kind: String, pub count: u64, pub path: String, pub done: bool, pub message: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    pub id: String, pub timestamp: i64, pub kind: String, pub original: String,
    pub destination: String, pub status: String, pub error: Option<String>, pub undo_eligible: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub file: FileRow, pub risk: String, pub reason: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub source: String, pub destination: String, pub kind: String, pub reason: String,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn classify() {
        assert_eq!(category(Path::new("REPORT.PDF")), "PDFs");
        assert_eq!(category(Path::new("archive.tar.gz")), "Archives");
        assert_eq!(category(Path::new("noextension")), "Other");
    }
}

