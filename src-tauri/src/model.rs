use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub type Result<T> = std::result::Result<T, String>;
pub fn timestamp(t: std::io::Result<SystemTime>) -> i64 {
    t.ok()
        .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
        .map(|v| v.as_secs() as i64)
        .unwrap_or(0)
}
pub fn now() -> i64 {
    timestamp(Ok(SystemTime::now()))
}

pub fn category(path: &Path) -> &'static str {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let has = |names: &[&str]| parts.iter().any(|p| names.contains(&p.as_str()));
    if has(&["windows", "system volume information", "$recycle.bin"]) {
        return "Windows system";
    }
    if has(&[
        "steamapps",
        "xboxgames",
        "epic games",
        "gog games",
        "riot games",
    ]) {
        return "Games";
    }
    if has(&[
        "node_modules",
        ".cargo",
        ".rustup",
        ".venv",
        "venv",
        "target",
    ]) {
        return "Developer dependencies";
    }
    if has(&["program files", "program files (x86)", "windowsapps"]) {
        return "Installed applications";
    }
    if has(&["cache", "caches", "code cache", "gpucache"]) {
        return "Application caches";
    }
    if has(&["temp", "tmp"]) {
        return "Temporary files";
    }
    let ext_lower = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(
        ext_lower.as_str(),
        "vhd" | "vhdx" | "vmdk" | "vdi" | "qcow2"
    ) {
        return "Virtual machines";
    }
    if matches!(ext_lower.as_str(), "bak" | "backup" | "bkf") {
        return "Backups";
    }
    if has(&["appdata"]) {
        return "Application data";
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => "PDFs",
        "doc" | "docx" | "txt" | "rtf" | "odt" | "md" => "Documents",
        "xls" | "xlsx" | "csv" | "ods" => "Spreadsheets",
        "ppt" | "pptx" | "odp" => "Presentations",
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tiff" | "svg" | "heic" => "Images",
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" => "Videos",
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" => "Audio",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" => "Archives",
        "exe" | "msi" | "msix" | "appx" => "Installers",
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "java" | "c" | "cpp" | "h" | "go" | "cs"
        | "html" | "css" | "json" | "toml" | "yaml" | "yml" => "Source code",
        "ttf" | "otf" | "woff" | "woff2" => "Fonts",
        "epub" | "mobi" | "azw" | "azw3" => "E-books",
        "iso" | "pak" => "Games",
        _ => "Other",
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRow {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub category: String,
    pub size: u64,
    pub modified: i64,
    pub created: i64,
    pub is_dir: bool,
    pub allocated: Option<u64>,
}
pub fn allocated_size(path: &Path, metadata: &std::fs::Metadata) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::{ffi::OsStrExt, fs::MetadataExt};
        use windows_sys::Win32::{
            Foundation::{GetLastError, SetLastError},
            Storage::FileSystem::GetCompressedFileSizeW,
        };
        // Query sparse and compressed files. Ordinary files retain their logical
        // size without an additional filesystem call.
        if !metadata.is_file() || metadata.file_attributes() & (0x200 | 0x800) == 0 {
            return None;
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut high = 0u32;
        unsafe {
            SetLastError(0);
            let low = GetCompressedFileSizeW(wide.as_ptr(), &mut high);
            if low == u32::MAX && GetLastError() != 0 {
                None
            } else {
                Some(((high as u64) << 32) | low as u64)
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (path, metadata);
        None
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: String,
    pub exclusions: Vec<String>,
    pub protected: Vec<String>,
    pub default_locations: Vec<String>,
    pub max_workers: usize,
    pub automation_enabled: bool,
    pub indexing_enabled: bool,
    pub notifications: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            exclusions: vec!["$Recycle.Bin".into(), "System Volume Information".into()],
            protected: vec![],
            default_locations: vec![],
            max_workers: 2,
            automation_enabled: false,
            indexing_enabled: true,
            notifications: true,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub source: String,
    pub destination: String,
    pub extension: String,
    pub enabled: bool,
    pub preview: bool,
    pub conflict: String,
    #[serde(default = "default_action")]
    pub action: String,
    #[serde(default = "default_trigger")]
    pub trigger: String,
}
fn default_action() -> String {
    "move".into()
}
fn default_trigger() -> String {
    "created".into()
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub kind: String,
    pub count: u64,
    pub path: String,
    pub done: bool,
    pub message: Option<String>,
    pub stats: Option<ScanStats>,
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStats {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub skipped: u64,
    pub errors: u64,
    pub elapsed_ms: u64,
    pub paused: bool,
}
#[derive(Serialize)]
pub struct Health {
    pub path: String,
    pub status: String,
    pub detail: String,
    pub mode: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    pub path: String,
    pub database_bytes: u64,
    pub wal_bytes: u64,
    pub shared_bytes: u64,
    pub integrity: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    pub id: String,
    pub timestamp: i64,
    pub kind: String,
    pub original: String,
    pub destination: String,
    pub status: String,
    pub error: Option<String>,
    pub undo_eligible: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub file: FileRow,
    pub risk: String,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub source: String,
    pub destination: String,
    pub kind: String,
    pub reason: String,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classify() {
        assert_eq!(category(Path::new("REPORT.PDF")), "PDFs");
        assert_eq!(category(Path::new("archive.tar.gz")), "Archives");
        assert_eq!(category(Path::new("noextension")), "Other");
    }
}
