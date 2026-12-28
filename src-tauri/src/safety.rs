use crate::{
    db::err,
    model::{Result, Settings},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub volume: u64,
    pub index: u64,
    pub links: u64,
    pub size: u64,
    pub modified_ns: u128,
}

pub fn identity(path: &Path) -> Result<Identity> {
    let file = fs::File::open(path).map_err(err)?;
    let m = file.metadata().map_err(err)?;
    if !m.is_file() {
        return Err("Only regular files are supported".into());
    }
    let ns = m
        .modified()
        .map_err(err)?
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(err)?
        .as_nanos();
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(Identity {
            volume: info.dwVolumeSerialNumber as u64,
            index: ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
            links: info.nNumberOfLinks as u64,
            size: m.len(),
            modified_ns: ns,
        })
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(Identity {
            volume: m.dev(),
            index: m.ino(),
            links: m.nlink(),
            size: m.len(),
            modified_ns: ns,
        })
    }
}
pub fn redirected(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}
pub fn clean_path(path: &Path, must_exist: bool) -> Result<PathBuf> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("An absolute path without parent traversal is required".into());
    }
    #[cfg(windows)]
    {
        use std::path::Component;
        let text = path.to_string_lossy();
        if text.starts_with("\\\\?\\") || text.starts_with("\\\\.\\") {
            return Err("Device paths are blocked".into());
        }
        for component in path.components() {
            if let Component::Normal(name) = component {
                let n = name.to_string_lossy();
                let stem = n
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .trim_end()
                    .to_ascii_uppercase();
                let numbered = stem.len() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && matches!(stem.as_bytes()[3], b'1'..=b'9');
                if n.ends_with(['.', ' '])
                    || n.chars().any(|c| c < ' ' || "<>:\"|?*".contains(c))
                    || matches!(
                        stem.as_str(),
                        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                    )
                    || numbered
                {
                    return Err(
                        "Reserved Windows filenames and alternate streams are blocked".into(),
                    );
                }
            }
        }
    }
    // Check each existing component before canonicalization so redirects cannot be hidden.
    for p in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match fs::symlink_metadata(p) {
            Ok(m) if redirected(&m) || m.file_type().is_symlink() => {
                return Err(format!("Filesystem redirect is blocked: {}", p.display()))
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(err(e)),
        }
    }
    if must_exist {
        return dunce::canonicalize(path).map_err(err);
    }
    let mut ancestor = path;
    let mut suffix = Vec::new();
    while !ancestor.exists() {
        suffix.push(
            ancestor
                .file_name()
                .ok_or("Destination has no existing parent")?
                .to_os_string(),
        );
        ancestor = ancestor
            .parent()
            .ok_or("Destination has no existing parent")?;
    }
    let mut base = dunce::canonicalize(ancestor).map_err(err)?;
    for part in suffix.into_iter().rev() {
        base.push(part);
    }
    Ok(base)
}
fn key(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}
fn within(path: &Path, base: &Path) -> bool {
    let p = key(path);
    let b = key(base);
    !b.is_empty() && (p == b || p.starts_with(&(b + "\\")))
}
pub fn user_temp(path: &Path) -> bool {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| within(path, &p.join("Temp")))
        .unwrap_or(false)
}
pub fn protected(path: &Path, settings: &Settings) -> bool {
    let mut roots: Vec<PathBuf> = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "OneDrive",
        "OneDriveCommercial",
        "OneDriveConsumer",
    ]
    .iter()
    .filter_map(|k| std::env::var_os(k).map(PathBuf::from))
    .collect();
    roots.extend(settings.protected.iter().map(PathBuf::from));
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let home = PathBuf::from(home);
        if within(path, &home.join("AppData")) && !user_temp(path) {
            return true;
        }
        for name in [
            "Dropbox",
            "Google Drive",
            "iCloudDrive",
            "OneDrive",
            "AppData\\Local\\Programs",
            "AppData\\Local\\Packages",
        ] {
            roots.push(home.join(name));
        }
    }
    if roots.iter().any(|p| within(path, p)) {
        return true;
    }
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    if parts.iter().any(|p| {
        matches!(
            p.as_str(),
            ".git"
                | "system volume information"
                | "$recycle.bin"
                | "boot"
                | "efi"
                | "steamapps"
                | "windowsapps"
                | "xboxgames"
                | "epic games"
                | "gog games"
                | "riot games"
                | "node_modules"
                | ".venv"
                | ".cargo"
                | ".rustup"
                | ".gitworktrees"
        )
    }) {
        return true;
    }
    // Protect every file in a repository, including worktrees with a .git file.
    let mut ancestors = path.ancestors();
    let mut repo = false;
    for p in &mut ancestors {
        if p.join(".git").exists() {
            repo = true;
            break;
        }
        #[cfg(test)]
        if p.join(".filesense-test-sandbox").is_file() {
            break;
        }
    }
    if repo {
        return true;
    }
    if path.parent().map(|p| p.parent().is_none()).unwrap_or(false) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            name.as_str(),
            "pagefile.sys"
                | "hiberfil.sys"
                | "swapfile.sys"
                | "bootmgr"
                | "bootnxt"
                | "dumpstack.log"
                | "ntuser.dat"
        ) {
            return true;
        }
    }
    matches!(
        path.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "vhd" | "vhdx" | "vmdk" | "vdi" | "qcow2"
    )
}
pub fn validate_source(path: &Path, settings: &Settings) -> Result<(PathBuf, Identity)> {
    let p = clean_path(path, true)?;
    if protected(&p, settings) {
        return Err("This location or file is protected".into());
    }
    let id = identity(&p)?;
    if id.links > 1 {
        return Err("Files with multiple hard links are protected".into());
    }
    Ok((p, id))
}
pub fn validate_destination(path: &Path, settings: &Settings) -> Result<PathBuf> {
    let p = clean_path(path, false)?;
    if protected(&p, settings) {
        return Err("Destination is protected".into());
    }
    Ok(p)
}
pub fn fixed_local(path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        let text = path.to_string_lossy();
        if text.starts_with("\\\\") {
            return Err("Network and device paths are protected".into());
        }
        let root = path.ancestors().last().ok_or("Drive root is unavailable")?;
        let wide: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
        if unsafe { GetDriveTypeW(wide.as_ptr()) } != 3 {
            return Err("Changes are limited to fixed local drives".into());
        }
    }
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}
pub fn free_space(path: &Path) -> Result<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0;
        if unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(err(std::io::Error::last_os_error()));
        }
        Ok(free)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Free space checks require Windows".into())
    }
}
pub fn write_pointer(pointer: &Path, dest: &Path) -> Result<()> {
    use std::io::Write;
    let temp = pointer.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(err)?;
    f.write_all(
        serde_json::to_string(&dest.to_string_lossy())
            .map_err(err)?
            .as_bytes(),
    )
    .map_err(err)?;
    f.sync_all().map_err(err)?;
    drop(f);
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let from: Vec<u16> = temp.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = pointer.as_os_str().encode_wide().chain(Some(0)).collect();
        if unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(err(std::io::Error::last_os_error()));
        }
    }
    #[cfg(not(windows))]
    fs::rename(temp, pointer).map_err(err)?;
    Ok(())
}
pub fn index_location(data: &Path) -> Result<PathBuf> {
    let pointer = data.join("index-location.json");
    if !pointer.exists() {
        return Ok(data.join("filesense.sqlite3"));
    }
    let raw: String = serde_json::from_slice(&fs::read(&pointer).map_err(err)?).map_err(err)?;
    let path = clean_path(Path::new(&raw), true)?;
    fixed_local(&path)?;
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let id = name
        .strip_prefix("filesense-")
        .and_then(|s| s.strip_suffix(".sqlite3"))
        .and_then(|s| uuid::Uuid::parse_str(s).ok());
    if id.is_none() || !path.is_file() {
        return Err("Invalid index location. Restore the index location configuration before starting FileSense.".into());
    }
    Ok(path)
}
pub fn ensure_parent(path: &Path, settings: &Settings) -> Result<()> {
    let parent = path.parent().ok_or("Destination has no parent")?;
    let mut missing = vec![];
    let mut p = parent;
    while !p.exists() {
        missing.push(p.to_path_buf());
        p = p.parent().ok_or("No existing parent")?;
    }
    for dir in missing.into_iter().rev() {
        let checked = validate_destination(&dir, settings)?;
        fixed_local(&checked)?;
        fs::create_dir(&checked).map_err(err)?;
        clean_path(&checked, true)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn rejects_directory_redirects_when_symlinks_are_available() {
        let d = crate::test_support::tempdir();
        let target = d.path().join("target");
        let link = d.path().join("redirect");
        fs::create_dir(&target).unwrap();
        if std::os::windows::fs::symlink_dir(&target, &link).is_err() {
            eprintln!("Symlink creation unavailable on this Windows account");
            return;
        }
        assert!(clean_path(&link, true).is_err());
        assert!(clean_path(&link.join("child"), false).is_err());
    }
    #[test]
    fn protection_and_boundaries() {
        let s = Settings {
            protected: vec!["C:\\safe".into()],
            ..Default::default()
        };
        assert!(protected(Path::new("C:\\safe\\a.txt"), &s));
        assert!(!protected(Path::new("C:\\safety\\a.txt"), &s));
        assert!(protected(Path::new("D:\\games\\steamapps\\x"), &s));
        assert!(protected(Path::new("D:\\x.vhdx"), &s));
    }
    #[test]
    fn rejects_traversal_and_missing() {
        let d = crate::test_support::tempdir();
        assert!(clean_path(&d.path().join("..").join("x"), false).is_err());
        assert!(clean_path(&d.path().join("missing"), true).is_err());
    }
}
