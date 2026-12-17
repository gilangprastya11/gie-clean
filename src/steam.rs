//! Reading Steam's text files (VDF): library folders, app manifests and backups.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The quoted strings on one line: `"path"  "D:\\Steam"` -> ["path", "D:\Steam"].
fn quoted(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut s = String::new();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        s.push(n);
                    }
                }
                '"' => break,
                _ => s.push(c),
            }
        }
        out.push(s);
    }
    out
}

/// Every value of `"key" "value"` pairs with this key, anywhere in the file.
pub fn values(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let q = quoted(l);
            (q.len() >= 2 && q[0].eq_ignore_ascii_case(key)).then(|| q[1].clone())
        })
        .collect()
}

pub fn first_value(text: &str, key: &str) -> Option<String> {
    values(text, key).into_iter().next()
}

/// Steam's own folder plus every library listed in `libraryfolders.vdf`.
pub fn library_roots(steam_path: &Path) -> Vec<PathBuf> {
    let mut roots = vec![steam_path.to_path_buf()];
    let vdf = steam_path.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = fs::read_to_string(vdf) {
        roots.extend(values(&text, "path").into_iter().map(PathBuf::from));
    }
    let mut seen = HashSet::new();
    roots
        .into_iter()
        .filter(|p| p.join("steamapps").is_dir())
        .filter(|p| {
            seen.insert(
                p.to_string_lossy()
                    .to_lowercase()
                    .trim_end_matches('\\')
                    .to_string(),
            )
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct AppManifest {
    pub appid: String,
    pub name: String,
    pub installdir: String,
}

/// Installed games in one library, from its `appmanifest_*.acf` files.
pub fn manifests(library: &Path) -> Vec<AppManifest> {
    let dir = library.join("steamapps");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
            continue;
        }
        let Ok(text) = fs::read_to_string(e.path()) else {
            continue;
        };
        if let Some(installdir) = first_value(&text, "installdir") {
            out.push(AppManifest {
                appid: first_value(&text, "appid").unwrap_or_default(),
                name: first_value(&text, "name").unwrap_or_default(),
                installdir,
            });
        }
    }
    out
}

/// What a Steam backup's `sku.sis` file says it contains.
#[derive(Debug, Clone, Default)]
pub struct BackupInfo {
    pub name: Option<String>,
    pub appids: Vec<String>,
}

pub fn parse_sku(text: &str) -> BackupInfo {
    let mut info = BackupInfo {
        name: first_value(text, "name"),
        appids: Vec::new(),
    };
    let mut in_apps = false;
    let mut depth = 0i32;
    let mut apps_depth = 0i32;
    for line in text.lines() {
        let q = quoted(line);
        let t = line.trim();
        if q.len() == 1 && q[0].eq_ignore_ascii_case("apps") {
            in_apps = true;
            apps_depth = depth + 1;
        }
        if t.starts_with('{') {
            depth += 1;
        } else if t.starts_with('}') {
            if in_apps && depth == apps_depth {
                in_apps = false;
            }
            depth -= 1;
        } else if in_apps
            && depth == apps_depth
            && q.len() >= 2
            && q[1].chars().all(|c| c.is_ascii_digit())
        {
            info.appids.push(q[1].clone());
        }
    }
    info
}

/// True if `dir` looks like a Steam backup: a `sku.sis` and at least one `.csd` file.
pub fn is_backup_dir(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let (mut sku, mut csd) = (false, false);
    for e in entries.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        sku |= n == "sku.sis";
        csd |= n.ends_with(".csd");
        if sku && csd {
            return true;
        }
    }
    false
}
