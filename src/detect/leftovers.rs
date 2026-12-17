//! AppData folders that no installed app seems to own.

use super::{app_keys, finding, note_personal_files};
use crate::env::Env;
use crate::model::{Category, Finding, Risk};
use crate::walk;

/// Folders that belong to Windows or are shared by many apps.
const KNOWN: &[&str] = &[
    "microsoft",
    "packages",
    "temp",
    "crashdumps",
    "d3dscache",
    "programs",
    "comms",
    "connecteddevicesplatform",
    "placeholdertilelogofolder",
    "virtualstore",
    "publishers",
    "history",
    "applicationdata",
    "temporaryinternetfiles",
    "squirreltemp",
    "cef",
    "cache",
    "backup",
    "nvidia",
    "nvidiacorporation",
    "intel",
    "google",
    "mozilla",
    "adobe",
    "sentry",
    "unrealengine",
    "unity",
    "npm",
    "npmcache",
    "pip",
    "windowsoobeapphost",
    "elevateddiagnostics",
    "github",
    "jetbrains",
    "fontcache",
    "iconcache",
    "identities",
    "media",
    "sun",
    "java",
    "apple",
    "applecomputer",
];

/// Does any installed app seem to own a folder with this name?
pub fn is_owned(folder_name: &str, env: &Env) -> bool {
    let mut key = walk::squash(folder_name);
    for suffix in ["updater", "launcher"] {
        if key.len() > suffix.len() + 3 {
            if let Some(stripped) = key.strip_suffix(suffix) {
                key = stripped.to_string();
            }
        }
    }
    if key.len() < 4 || KNOWN.contains(&key.as_str()) {
        return true; // Too short or too common to judge: leave it alone.
    }
    env.installed_apps.iter().any(|app| {
        let text = walk::squash(&format!("{} {} {}", app.name, app.publisher, app.location));
        text.contains(&key)
            || app_keys(app)
                .iter()
                .any(|k| k.len() >= 5 && key.contains(k.as_str()))
    })
}

/// `quiet_days`: folders changed more recently than this are probably in use, so skipped.
/// `saves_quiet_days`: the same, but for folders that hold saves.
pub fn find(env: &Env, min_bytes: u64, quiet_days: u64, saves_quiet_days: u64) -> Vec<Finding> {
    let mut out = Vec::new();
    for parent in [&env.local_appdata, &env.roaming_appdata, &env.local_low] {
        for dir in walk::subdirs(parent) {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if is_owned(&name, env) {
                continue;
            }
            let stats = walk::dir_stats(&dir);
            let days = stats.last_changed_days();
            if stats.bytes < min_bytes || days.is_some_and(|d| d < quiet_days) {
                continue;
            }
            let mut f = finding(
                Category::AppLeftover,
                Risk::Review,
                &dir,
                &stats,
                "No installed app matches this folder's name, so it may be left over from an app you \
                 removed. Portable apps and games from other launchers can also look like this.",
            );
            // Saves changed recently mean a game still in use, even if we can't tell which.
            let saves = note_personal_files(&mut f);
            if saves > 0 && days.is_some_and(|d| d < saves_quiet_days) {
                continue;
            }
            out.push(f);
        }
    }
    out
}
