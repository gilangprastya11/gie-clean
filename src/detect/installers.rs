//! Installer files in Downloads.

use super::{app_keys, finding, is_generic};
use crate::env::{Env, InstalledApp};
use crate::model::{Category, Finding, Risk};
use crate::walk;

const EXTS: &[&str] = &["exe", "msi", "msix", "msixbundle", "appx", "appxbundle"];

/// The installed app this installer belongs to, if any.
/// "SilverPalace_1.2.8_2345.exe" -> "Silver Palace".
pub fn matching_app<'a>(file_stem: &str, apps: &'a [InstalledApp]) -> Option<&'a InstalledApp> {
    let whole = walk::squash(file_stem);
    let parts: Vec<String> = walk::tokens(file_stem)
        .into_iter()
        .filter(|t| t.len() >= 5 && !is_generic(t) && !t.chars().all(|c| c.is_ascii_digit()))
        .collect();
    apps.iter().find(|app| {
        app_keys(app).iter().any(|key| {
            (key.len() >= 4 && whole.contains(key.as_str()))
                || parts.iter().any(|p| key.contains(p.as_str()))
        })
    })
}

pub fn find(env: &Env) -> Vec<Finding> {
    let mut out = Vec::new();
    for file in walk::files_recursive(&env.downloads, 3) {
        let ext = file
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !EXTS.contains(&ext.as_str()) {
            continue;
        }
        let stem = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let stats = walk::dir_stats(&file);
        let f = match matching_app(&stem, &env.installed_apps) {
            Some(app) => finding(
                Category::UsedInstaller,
                Risk::Safe,
                &file,
                &stats,
                format!(
                    "\"{}\" is already installed. You can download the installer again if needed.",
                    app.name
                ),
            ),
            None => finding(
                Category::UsedInstaller,
                Risk::Review,
                &file,
                &stats,
                "No installed app matches this installer. Keep it if you still plan to install it.",
            ),
        };
        out.push(f);
    }
    out
}
