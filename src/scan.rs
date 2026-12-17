//! Runs every detector. A scan only reads; it never changes anything on disk.

use crate::detect;
use crate::env::Env;
use crate::model::{Finding, Risk, ScanReport};
use std::collections::HashSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// Skip measuring the biggest folders (the slowest part).
    pub quick: bool,
    /// App leftovers smaller than this are not listed.
    pub min_leftover_bytes: u64,
    /// Folders smaller than this are not listed as large.
    pub min_large_bytes: u64,
    pub large_limit: usize,
    /// AppData folders changed within this many days are treated as in use.
    pub leftover_quiet_days: u64,
    /// The same, for AppData folders that hold saves.
    pub leftover_saves_quiet_days: u64,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            quick: false,
            min_leftover_bytes: 1 << 20,
            min_large_bytes: 1 << 30,
            large_limit: 15,
            leftover_quiet_days: 7,
            leftover_saves_quiet_days: 30,
        }
    }
}

pub fn norm(p: &Path) -> String {
    p.to_string_lossy()
        .to_lowercase()
        .trim_end_matches(['\\', '/'])
        .to_string()
}

pub fn is_inside(path: &Path, dir: &Path) -> bool {
    let (p, d) = (norm(path), norm(dir));
    !d.is_empty() && (p == d || p.starts_with(&format!("{d}\\")) || p.starts_with(&format!("{d}/")))
}

/// Windows, Program Files and the active drivers are never reported.
/// `Windows\Temp` is the one exception.
pub fn is_protected(path: &Path, env: &Env) -> bool {
    if is_inside(path, &env.windir.join("Temp")) {
        return false;
    }
    env.protected.iter().any(|p| is_inside(path, p))
}

pub fn scan(env: &Env, opts: &ScanOptions, progress: &mut dyn FnMut(&str)) -> ScanReport {
    let mut report = ScanReport {
        scanned_at_ms: now_ms(),
        ..Default::default()
    };
    let mut found: Vec<Finding> = Vec::new();

    progress("Checking installers in Downloads");
    found.extend(detect::installers::find(env));
    progress("Checking Steam libraries and backups");
    found.extend(detect::steam_dirs::find(env, &mut report.warnings));
    progress("Checking NVIDIA installer files");
    found.extend(detect::system::nvidia(env));
    progress("Checking temp files and crash dumps");
    found.extend(detect::system::temp_and_dumps(env));
    progress("Checking app leftovers in AppData");
    found.extend(detect::leftovers::find(
        env,
        opts.min_leftover_bytes,
        opts.leftover_quiet_days,
        opts.leftover_saves_quiet_days,
    ));
    progress("Checking caches");
    found.extend(detect::system::caches(env));

    // Nothing readable inside: report as a warning, not as a "0 B" item.
    found.retain(|f| {
        let blocked = f.bytes == 0 && f.unreadable > 0;
        if blocked {
            report.warnings.push(format!(
                "Could not look inside {} (needs administrator access).",
                f.path.display()
            ));
        }
        !blocked
    });

    // Safety net: drop anything protected, and anything listed twice.
    let mut seen = HashSet::new();
    found.retain(|f| !is_protected(&f.path, env) && seen.insert(norm(&f.path)));
    found.sort_by(|a, b| a.risk.cmp(&b.risk).then(b.bytes.cmp(&a.bytes)));
    // Number what can be deleted, in the order shown: 1, 2, 3...
    for (i, f) in found
        .iter_mut()
        .filter(|f| f.risk != Risk::InfoOnly)
        .enumerate()
    {
        f.number = Some(i + 1);
    }
    report.findings = found;

    if !opts.quick {
        progress("Measuring the biggest folders (this can take a few minutes)");
        let mut large = detect::large::find(env, opts.min_large_bytes, opts.large_limit, progress);
        large.retain(|f| !is_protected(&f.path, env));
        report.large_folders = large;
    }
    report
}
