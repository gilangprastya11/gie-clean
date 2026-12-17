//! Each detector looks for one kind of item and only reads the disk.

pub mod installers;
pub mod large;
pub mod leftovers;
pub mod steam_dirs;
pub mod system;

use crate::env::InstalledApp;
use crate::model::{Category, Finding, Risk};
use crate::walk::{self, DirStats};
use std::path::Path;

/// Builds a finding from a folder's (or file's) stats.
pub(crate) fn finding(
    category: Category,
    risk: Risk,
    path: &Path,
    stats: &DirStats,
    why: impl Into<String>,
) -> Finding {
    let mut notes = Vec::new();
    if stats.unreadable > 0 {
        notes.push(format!(
            "{} item(s) could not be read, so the real size may be bigger (may need administrator access).",
            stats.unreadable
        ));
    }
    Finding {
        category,
        risk,
        path: path.to_path_buf(),
        bytes: stats.bytes,
        unreadable: stats.unreadable,
        last_changed_days: stats.last_changed_days(),
        why: why.into(),
        notes,
        number: None,
        keep_folder: false,
    }
}

/// Adds a warning note if the folder holds what look like saves or screenshots,
/// judged by the files inside or by the folder's own name ("... Saves").
/// Returns how many such files were found (at least 1 if only the name says so).
pub(crate) fn note_personal_files(f: &mut Finding) -> u64 {
    let p = walk::find_personal_files(&f.path);
    let name_says_saves = f
        .path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().to_lowercase().contains("save"));
    if p.count > 0 {
        f.notes.push(format!(
            "Contains {} file(s) that look like saves or screenshots, e.g. {}. Back them up first if you want them.",
            p.count,
            p.examples.join(", ")
        ));
        p.count
    } else if name_says_saves {
        f.notes
            .push("Its name says it holds saves. Back it up first if you want them.".to_string());
        1
    } else {
        0
    }
}

/// Words too common to identify an app on their own.
const GENERIC: &[&str] = &[
    "setup",
    "install",
    "installer",
    "launcher",
    "windows",
    "win",
    "x64",
    "x86",
    "amd64",
    "arm64",
    "release",
    "update",
    "updater",
    "client",
    "global",
    "game",
    "games",
    "download",
    "downloader",
    "official",
    "portable",
    "full",
    "version",
    "latest",
    "stable",
    "beta",
    "oversea",
    "international",
    "microsoft",
    "intel",
    "nvidia",
    "google",
    "driver",
    "drivers",
    "support",
    "assistant",
    "service",
    "helper",
    "manager",
    "runtime",
    "redist",
    "tools",
    "studio",
    "desktop",
    "notebook",
    "starter",
    "player",
    "online",
    "english",
    "global",
    "software",
    "program",
    "system",
];

/// Short keys that name an app: its name up to the first version number, its
/// publisher, and its install folder's name. "WinRAR 7.23 (64-bit)" -> "winrar".
pub(crate) fn app_keys(app: &InstalledApp) -> Vec<String> {
    let mut keys = Vec::new();
    let base: Vec<&str> = app
        .name
        .split_whitespace()
        .take_while(|w| !w.starts_with('(') && !w.chars().any(|c| c.is_ascii_digit()))
        .collect();
    keys.push(walk::squash(&base.join(" ")));
    keys.push(walk::squash(&app.publisher));
    if let Some(dir) = Path::new(app.location.trim_end_matches('\\')).file_name() {
        keys.push(walk::squash(&dir.to_string_lossy()));
    }
    keys.retain(|k| k.len() >= 4 && !GENERIC.contains(&k.as_str()));
    keys.sort();
    keys.dedup();
    keys
}

pub(crate) fn is_generic(token: &str) -> bool {
    GENERIC.contains(&token)
}
