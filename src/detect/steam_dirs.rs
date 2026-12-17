//! Steam: folders left by uninstalled games, and Steam backups.

use super::{finding, note_personal_files};
use crate::env::Env;
use crate::model::{Category, Finding, Risk};
use crate::steam;
use crate::walk;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

/// Folders where a Steam backup might have been saved.
fn backup_candidates(env: &Env) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = env.fixed_drives.clone();
    roots.extend([
        env.downloads.clone(),
        env.user_profile.join("Documents"),
        env.user_profile.join("Desktop"),
    ]);

    let mut out = Vec::new();
    for root in roots {
        for child in walk::subdirs(&root) {
            if crate::scan::is_protected(&child, env) {
                continue;
            }
            out.extend(walk::subdirs(&child));
            out.push(child);
        }
    }
    out
}

pub fn find(env: &Env, warnings: &mut Vec<String>) -> Vec<Finding> {
    let mut out = Vec::new();
    let libraries = env
        .steam_path
        .as_deref()
        .map(steam::library_roots)
        .unwrap_or_default();

    // Every game Steam has an install record for, in any library.
    let manifests: Vec<steam::AppManifest> =
        libraries.iter().flat_map(|l| steam::manifests(l)).collect();
    let installed_dirs: HashSet<String> = manifests
        .iter()
        .map(|m| m.installdir.to_lowercase())
        .collect();
    let installed_ids: HashSet<&str> = manifests.iter().map(|m| m.appid.as_str()).collect();

    // 1. Folders in steamapps\common that no manifest refers to.
    for lib in &libraries {
        let common = lib.join("steamapps").join("common");
        for dir in walk::subdirs(&common) {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if installed_dirs.contains(&name) {
                continue;
            }
            let stats = walk::dir_stats(&dir);
            let (risk, why) = if stats.files == 0 && stats.unreadable == 0 {
                (
                    Risk::Safe,
                    "Empty folder from a game Steam no longer has installed.",
                )
            } else {
                (
                    Risk::Review,
                    "Steam has no install record for this folder, so the game is not installed. \
                     It is leftover data; reinstalling from Steam downloads the game again.",
                )
            };
            let mut f = finding(Category::SteamLeftover, risk, &dir, &stats, why);
            note_personal_files(&mut f);
            out.push(f);
        }
    }

    // 2. Steam backups (sku.sis + .csd files), anywhere near the top of a drive.
    let mut seen = HashSet::new();
    for dir in backup_candidates(env) {
        if !steam::is_backup_dir(&dir) || !seen.insert(dir.to_string_lossy().to_lowercase()) {
            continue;
        }
        let info = fs::read_to_string(dir.join("sku.sis"))
            .map(|t| steam::parse_sku(&t))
            .unwrap_or_default();
        let name = info.name.clone().unwrap_or_else(|| "a game".into());
        let installed = info
            .appids
            .iter()
            .any(|id| installed_ids.contains(id.as_str()));
        let why = if installed {
            format!(
                "Steam backup of \"{name}\". The game is installed through Steam, so this is only \
                 needed to reinstall it without downloading."
            )
        } else {
            format!("Steam backup of \"{name}\". The game is not installed; keep this if you plan to restore it.")
        };
        out.push(finding(
            Category::SteamBackup,
            Risk::Review,
            &dir,
            &walk::dir_stats(&dir),
            why,
        ));
    }

    if env.steam_path.is_some() && libraries.is_empty() {
        warnings.push("Steam is installed, but no Steam library could be read.".into());
    }
    out
}
