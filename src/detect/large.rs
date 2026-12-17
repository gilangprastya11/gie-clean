//! The biggest folders, for the user to judge. Never marked as safe.

use super::finding;
use crate::env::Env;
use crate::model::{Category, Finding, Risk};
use crate::walk;
use std::path::PathBuf;

/// System folders skipped at the top of a drive.
const SKIP: &[&str] = &[
    "$recycle.bin",
    "system volume information",
    "recovery",
    "$winreagent",
    "perflogs",
    "config.msi",
    "programdata",
    "users",
    "onedrivetemp",
    "$windows.~bt",
    "$windows.~ws",
    "msocache",
];

pub fn find(
    env: &Env,
    min_bytes: u64,
    limit: usize,
    progress: &mut dyn FnMut(&str),
) -> Vec<Finding> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for drive in &env.fixed_drives {
        for dir in walk::subdirs(drive) {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !SKIP.contains(&name.as_str()) && !crate::scan::is_protected(&dir, env) {
                candidates.push(dir);
            }
        }
    }
    // The user's own folders (Downloads, Videos, AppData, ...) instead of all of C:\Users.
    candidates.extend(walk::subdirs(&env.user_profile));

    let mut out: Vec<Finding> = candidates
        .iter()
        .filter_map(|dir| {
            progress(&format!("Measuring {}", dir.display()));
            let stats = walk::dir_stats(dir);
            (stats.bytes >= min_bytes).then(|| {
                finding(
                    Category::LargeFolder,
                    Risk::Review,
                    dir,
                    &stats,
                    "One of the biggest folders on this PC.",
                )
            })
        })
        .collect();
    out.sort_by_key(|f| std::cmp::Reverse(f.bytes));
    out.truncate(limit);

    // Say what is inside each big folder: its three biggest subfolders.
    for f in &mut out {
        progress(&format!("Looking inside {}", f.path.display()));
        let mut inside: Vec<(u64, String)> = walk::subdirs(&f.path)
            .iter()
            .map(|d| {
                let name = d.file_name().map(|n| n.to_string_lossy().into_owned());
                (walk::dir_stats(d).bytes, name.unwrap_or_default())
            })
            .filter(|(b, _)| *b > 0)
            .collect();
        inside.sort_by_key(|(b, _)| std::cmp::Reverse(*b));
        if inside.len() > 1 {
            let top: Vec<String> = inside
                .iter()
                .take(3)
                .map(|(b, n)| format!("{n} ({})", crate::report::human_size(*b)))
                .collect();
            f.notes.push(format!("Biggest inside: {}", top.join(", ")));
        }
    }
    out
}
