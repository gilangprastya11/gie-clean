//! Where things are on this PC. Tests build an `Env` by hand that points at fake folders.

use crate::steam;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstalledApp {
    pub name: String,
    pub publisher: String,
    pub location: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Env {
    pub user_profile: PathBuf,
    pub downloads: PathBuf,
    pub local_appdata: PathBuf,
    pub roaming_appdata: PathBuf,
    pub local_low: PathBuf,
    pub program_data: PathBuf,
    pub temp: PathBuf,
    pub windir: PathBuf,
    /// Folders that are never reported, such as Windows and Program Files.
    pub protected: Vec<PathBuf>,
    pub steam_path: Option<PathBuf>,
    /// Roots of fixed (non-removable) drives, such as `C:\` and `D:\`.
    pub fixed_drives: Vec<PathBuf>,
    pub installed_apps: Vec<InstalledApp>,
}

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Replaces `%NAME%` with environment variables, as Windows does.
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn downloads_folder(profile: &Path) -> PathBuf {
    const DOWNLOADS_ID: &str = "{374DE290-123F-4565-9164-39C4925E467B}";
    let key = r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(key)
        .and_then(|k| k.get_value::<String, _>(DOWNLOADS_ID))
        .map(|v| PathBuf::from(expand_env(&v)))
        .unwrap_or_else(|_| profile.join("Downloads"))
}

fn steam_path() -> Option<PathBuf> {
    let from_reg = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .and_then(|k| k.get_value::<String, _>("SteamPath"))
        .ok()
        .map(|p| PathBuf::from(p.replace('/', "\\")));
    from_reg
        .or_else(|| var("ProgramFiles(x86)").map(|p| p.join("Steam")))
        .filter(|p| p.join("steamapps").is_dir())
}

/// Apps from the three Uninstall registry keys ("Installed apps" in Settings).
fn uninstall_entries() -> Vec<InstalledApp> {
    let sources = [
        (
            HKEY_LOCAL_MACHINE,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];
    let mut out = Vec::new();
    for (hive, path) in sources {
        let Ok(root) = RegKey::predef(hive).open_subkey(path) else {
            continue;
        };
        for sub in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey(&sub) else {
                continue;
            };
            let get = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
            let name = get("DisplayName");
            if name.is_empty() {
                continue;
            }
            let mut location = get("InstallLocation");
            if location.is_empty() {
                // Fall back to the folder of the app's icon, if it has one.
                let icon = get("DisplayIcon");
                let icon = icon.split(',').next().unwrap_or("").trim_matches('"');
                if let Some(parent) = Path::new(icon).parent() {
                    location = parent.to_string_lossy().into_owned();
                }
            }
            out.push(InstalledApp {
                name,
                publisher: get("Publisher"),
                location,
            });
        }
    }
    out
}

/// Store apps, from the folder names in `%LOCALAPPDATA%\Packages`,
/// such as `Claude_pzs8sxrjxfjjc` -> "Claude".
fn store_apps(local_appdata: &Path) -> Vec<InstalledApp> {
    crate::walk::subdirs(&local_appdata.join("Packages"))
        .into_iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .map(|n| {
            let family = n.split('_').next().unwrap_or(&n).to_string();
            InstalledApp {
                name: family.replace('.', " "),
                ..Default::default()
            }
        })
        .collect()
}

/// Steam games count as installed apps too: their AppData folders are not leftovers.
fn steam_apps(steam: Option<&Path>) -> Vec<InstalledApp> {
    let Some(steam) = steam else {
        return Vec::new();
    };
    steam::library_roots(steam)
        .iter()
        .flat_map(|lib| steam::manifests(lib))
        .map(|m| InstalledApp {
            name: m.name,
            publisher: String::new(),
            location: m.installdir,
        })
        .collect()
}

#[cfg(windows)]
fn fixed_drives() -> Vec<PathBuf> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    const DRIVE_FIXED: u32 = 3;
    (b'A'..=b'Z')
        .map(|l| format!("{}:\\", l as char))
        .filter(|root| {
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: `wide` is a valid, NUL-terminated UTF-16 string that outlives the call.
            unsafe { GetDriveTypeW(wide.as_ptr()) == DRIVE_FIXED }
        })
        .map(PathBuf::from)
        .collect()
}

#[cfg(not(windows))]
fn fixed_drives() -> Vec<PathBuf> {
    Vec::new()
}

/// Finds the real folders on this PC.
pub fn discover() -> Env {
    let user_profile = var("USERPROFILE").unwrap_or_else(|| PathBuf::from(r"C:\Users\Default"));
    let local_appdata = var("LOCALAPPDATA").unwrap_or_else(|| user_profile.join(r"AppData\Local"));
    let windir = var("windir").unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let steam_path = steam_path();

    let mut protected = vec![windir.clone()];
    for v in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        if let Some(p) = var(v) {
            protected.push(p);
        }
    }

    let mut installed_apps = uninstall_entries();
    installed_apps.extend(store_apps(&local_appdata));
    installed_apps.extend(steam_apps(steam_path.as_deref()));

    Env {
        downloads: downloads_folder(&user_profile),
        roaming_appdata: var("APPDATA").unwrap_or_else(|| user_profile.join(r"AppData\Roaming")),
        local_low: user_profile.join(r"AppData\LocalLow"),
        program_data: var("ProgramData").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData")),
        temp: var("TEMP").unwrap_or_else(|| local_appdata.join("Temp")),
        protected,
        steam_path,
        fixed_drives: fixed_drives(),
        installed_apps,
        local_appdata,
        windir,
        user_profile,
    }
}
