//! Files PC Clean keeps for itself: the last scan and the deletion log.
//! They live in `%LOCALAPPDATA%\PC Clean\data`, or in `GIE_CLEAN_HOME` if that is set (tests).
//! The installer puts the program itself in `%LOCALAPPDATA%\PC Clean`, so the data has its own
//! subfolder, which uninstalling leaves alone.
//! Older locations are moved once by [`move_old_dir`].

use crate::model::ScanReport;
use std::fs;
use std::io;
use std::path::PathBuf;

/// The app's folder name in `%LOCALAPPDATA%`.
pub const DIR_NAME: &str = "PC Clean";
/// The data subfolder inside it.
pub const DATA_DIR_NAME: &str = "data";
/// The folder name used before the app was called PC Clean.
pub const OLD_DIR_NAME: &str = "gie-clean";
/// The files PC Clean keeps.
const FILES: [&str; 2] = ["deletions.log", "last-scan.json"];

fn test_home() -> Option<PathBuf> {
    std::env::var_os("GIE_CLEAN_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn local_appdata() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn dir() -> PathBuf {
    test_home().unwrap_or_else(|| local_appdata().join(DIR_NAME).join(DATA_DIR_NAME))
}

/// Moves the log and last scan from where older versions kept them into
/// `%LOCALAPPDATA%\PC Clean\data`:
/// - `%LOCALAPPDATA%\gie-clean` (before 0.3), moved as a whole folder;
/// - files lying directly in `%LOCALAPPDATA%\PC Clean` (early 0.3 builds).
///
/// Does nothing once the data folder exists, so it is safe to call on every start and never
/// overwrites anything. Returns whether it moved anything.
pub fn move_old_dir() -> io::Result<bool> {
    if test_home().is_some() {
        return Ok(false);
    }
    let base = local_appdata();
    let new = dir();
    if fs::symlink_metadata(&new).is_ok() {
        return Ok(false);
    }
    let old = base.join(OLD_DIR_NAME);
    if old.is_dir() {
        fs::create_dir_all(base.join(DIR_NAME))?;
        fs::rename(&old, &new)?;
        return Ok(true);
    }
    let flat = base.join(DIR_NAME);
    let found: Vec<&str> = FILES
        .into_iter()
        .filter(|n| flat.join(n).is_file())
        .collect();
    if found.is_empty() {
        return Ok(false);
    }
    fs::create_dir_all(&new)?;
    for n in found {
        fs::rename(flat.join(n), new.join(n))?;
    }
    Ok(true)
}

pub fn scan_file() -> PathBuf {
    dir().join("last-scan.json")
}

pub fn log_file() -> PathBuf {
    dir().join("deletions.log")
}

pub fn save_scan(report: &ScanReport) -> io::Result<()> {
    fs::create_dir_all(dir())?;
    let json = serde_json::to_string_pretty(report).map_err(io::Error::other)?;
    // Write to a side file first, so a crash never leaves a half-written scan behind.
    let tmp = dir().join("last-scan.json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, scan_file())
}

/// `Ok(None)` if no scan has been saved yet.
pub fn load_scan() -> io::Result<Option<ScanReport>> {
    let text = match fs::read_to_string(scan_file()) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(io::Error::other)
}
