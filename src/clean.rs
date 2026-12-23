//! Deletes the items the user picked from the last scan.
//!
//! Steps, from the README: check each item again (still found by a fresh scan, unchanged
//! since the scan the user saw, not protected, not in use), then delete only what passed,
//! measure what is really gone, and log every action.

use crate::env::Env;
use crate::model::{Category, Finding, Risk, ScanReport};
use crate::report::human_size;
use crate::scan::{is_inside, is_protected, norm};
use crate::win::{self, RecycleResult};
use crate::{steam, walk};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A scan older than this must be repeated before deleting from it.
pub const MAX_SCAN_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Move to the Recycle Bin (the default).
    Recycle,
    /// Delete permanently; cannot be undone.
    Permanent,
}

// ---------------------------------------------------------------------------
// Picking items
// ---------------------------------------------------------------------------

/// Turns words like `1 3 5-7`, `2,4` or `safe` into item numbers from the saved scan.
pub fn parse_selection(words: &[String], saved: &ScanReport) -> Result<Vec<usize>, String> {
    let max = saved
        .findings
        .iter()
        .filter_map(|f| f.number)
        .max()
        .ok_or("The last scan found nothing that can be deleted.")?;
    let mut picks = Vec::new();
    for part in words
        .iter()
        .flat_map(|w| w.split(','))
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        if part.eq_ignore_ascii_case("safe") {
            let before = picks.len();
            picks.extend(
                saved
                    .findings
                    .iter()
                    .filter(|f| f.risk == Risk::Safe)
                    .filter_map(|f| f.number),
            );
            if picks.len() == before {
                return Err("The last scan has no SAFE items.".into());
            }
            continue;
        }
        let bad = || {
            format!("\"{part}\" is not an item number. Use the numbers from the scan, like 1 3 5-7, or \"safe\".")
        };
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let a: usize = a.trim().parse().map_err(|_| bad())?;
        let b: usize = b.trim().parse().map_err(|_| bad())?;
        if a == 0 || b == 0 || a > max || b > max {
            return Err(format!(
                "There is no item {part}. The last scan has items 1 to {max}."
            ));
        }
        if a > b {
            return Err(format!("\"{part}\" is backwards. Write it as {b}-{a}."));
        }
        picks.extend(a..=b);
    }
    picks.sort_unstable();
    picks.dedup();
    if picks.is_empty() {
        return Err("Pick at least one item number, or \"safe\".".into());
    }
    Ok(picks)
}

/// Refuses scans that are too old, or that claim to come from the future.
pub fn check_scan_age(saved: &ScanReport, now_ms: u64) -> Result<(), String> {
    let age = Duration::from_millis(now_ms.saturating_sub(saved.scanned_at_ms));
    if saved.scanned_at_ms == 0 || saved.scanned_at_ms > now_ms + 60_000 {
        return Err("The saved scan has no valid time. Scan again.".into());
    }
    if age > MAX_SCAN_AGE {
        return Err(format!(
            "The last scan is {} hours old, so it may be out of date. Scan again.",
            age.as_secs() / 3600
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Checking again before deleting
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct PlanItem {
    pub number: usize,
    /// The item as the fresh scan sees it.
    pub finding: Finding,
    /// What will be removed: the item itself, or what is inside it (`keep_folder`).
    pub targets: Vec<PathBuf>,
    pub bytes: u64,
    /// Things inside a kept folder that changed after the scan, so are left alone.
    pub changed_inside: usize,
    /// What inside a kept folder can't go right now (in use, or access denied). Not in
    /// `targets` or `bytes`, so the size shown before confirming is what will really go.
    pub blocked: Problems,
}

#[derive(Debug, Clone)]
pub struct Skipped {
    pub number: usize,
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    pub skipped: Vec<Skipped>,
}

impl Plan {
    pub fn bytes(&self) -> u64 {
        self.items.iter().map(|i| i.bytes).sum()
    }
}

/// Main folders that must never be deleted, nor anything that contains them.
fn key_folders(env: &Env) -> Vec<PathBuf> {
    let mut keys = vec![
        env.user_profile.clone(),
        env.user_profile.join("Documents"),
        env.user_profile.join("Desktop"),
        env.user_profile.join("Pictures"),
        env.user_profile.join("Videos"),
        env.user_profile.join("Music"),
        env.user_profile.join("Saved Games"),
        env.downloads.clone(),
        env.local_appdata.clone(),
        env.roaming_appdata.clone(),
        env.local_low.clone(),
        env.program_data.clone(),
        env.temp.clone(),
        env.windir.clone(),
    ];
    keys.extend(env.protected.iter().cloned());
    keys.extend(env.fixed_drives.iter().cloned());
    if let Some(steam_path) = &env.steam_path {
        keys.push(steam_path.clone());
        for lib in steam::library_roots(steam_path) {
            keys.push(lib.join("steamapps").join("common"));
            keys.push(lib);
        }
    }
    keys.retain(|k| !k.as_os_str().is_empty());
    keys
}

/// Why `path` must not be deleted, if there is a reason. With `emptying`, only what is
/// inside will go, so `path` may itself be a main folder such as Temp, but must not contain one.
fn refuse_reason(path: &Path, env: &Env, keys: &[PathBuf], emptying: bool) -> Option<String> {
    if !path.is_absolute() || path.parent().is_none() || win::drive_of(path).is_none() {
        return Some("Not a full path on a drive.".into());
    }
    if is_protected(path, env) {
        return Some("It is inside a protected Windows or Program Files folder.".into());
    }
    let main_inside = |k: &PathBuf| is_inside(k, path) && !(emptying && norm(k) == norm(path));
    if keys.iter().any(main_inside) {
        return Some("It is (or contains) a main Windows, user or Steam folder.".into());
    }
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => {
            Some("It is a link to another place, so it is left alone.".into())
        }
        _ => None,
    }
}

fn after(t: io::Result<SystemTime>, since: SystemTime) -> bool {
    t.is_ok_and(|t| t > since)
}

/// Was anything under `root` (itself included) created or modified after `since`?
/// Links are checked themselves but never followed.
pub fn touched_since(root: &Path, since: SystemTime) -> bool {
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let Ok(m) = fs::symlink_metadata(&path) else {
            continue;
        };
        if after(m.modified(), since) || after(m.created(), since) {
            return true;
        }
        if m.is_dir() && !m.file_type().is_symlink() {
            if let Ok(rd) = fs::read_dir(&path) {
                stack.extend(rd.flatten().map(|e| e.path()));
            }
        }
    }
    false
}

fn skip(number: usize, path: &Path, reason: impl Into<String>) -> Skipped {
    Skipped {
        number,
        path: path.to_path_buf(),
        reason: reason.into(),
    }
}

/// Checks each picked item against a fresh scan and the disk, and lists what would be removed.
/// Reads only.
pub fn prepare(saved: &ScanReport, picks: &[usize], fresh: &ScanReport, env: &Env) -> Plan {
    // Windows file times only tick every ~15 ms, so allow a second of margin: anything
    // touched in the second before the scan also counts as changed.
    let since = UNIX_EPOCH + Duration::from_millis(saved.scanned_at_ms.saturating_sub(1000));
    let keys = key_folders(env);
    let mut plan = Plan::default();

    for &n in picks {
        let Some(old) = saved.findings.iter().find(|f| f.number == Some(n)) else {
            continue; // parse_selection only returns numbers that exist.
        };
        let path = &old.path;
        let now = fresh.findings.iter().find(|f| {
            norm(&f.path) == norm(path) && f.category == old.category && f.risk != Risk::InfoOnly
        });
        let Some(now) = now else {
            let reason = if fs::symlink_metadata(path).is_err() {
                "Already gone."
            } else {
                "A fresh scan no longer lists it (it may have been used or reinstalled since). \
                 Scan again."
            };
            plan.skipped.push(skip(n, path, reason));
            continue;
        };
        let emptying = old.keep_folder || now.keep_folder;
        if let Some(reason) = refuse_reason(path, env, &keys, emptying) {
            plan.skipped.push(skip(n, path, reason));
            continue;
        }

        let mut item = PlanItem {
            number: n,
            finding: now.clone(),
            targets: Vec::new(),
            bytes: 0,
            changed_inside: 0,
            blocked: Problems::default(),
        };
        if emptying {
            let Ok(rd) = fs::read_dir(path) else {
                plan.skipped
                    .push(skip(n, path, "Could not open the folder."));
                continue;
            };
            let mut children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            children.sort();
            for child in children {
                if touched_since(&child, since) {
                    item.changed_inside += 1;
                } else if refuse_reason(&child, env, &keys, false).is_none()
                    && blockers(&child, &mut item.blocked) == 0
                {
                    item.bytes += walk::dir_stats(&child).bytes;
                    item.targets.push(child);
                }
            }
            item.blocked.name_programs();
            if item.targets.is_empty() {
                let reason = if item.blocked.count() > 0 {
                    format!("Nothing inside can go now: {}.", item.blocked.summary())
                } else if item.changed_inside > 0 {
                    "Everything inside changed after the scan, so it is left alone.".to_string()
                } else {
                    "Nothing left inside to delete.".to_string()
                };
                plan.skipped.push(skip(n, path, reason));
                continue;
            }
        } else {
            let stats = walk::dir_stats(path);
            if stats.bytes != old.bytes || touched_since(path, since) {
                plan.skipped.push(skip(
                    n,
                    path,
                    "It changed after the scan. Scan again to see it as it is now.",
                ));
                continue;
            }
            item.bytes = stats.bytes;
            item.targets.push(path.clone());
        }
        plan.items.push(item);
    }
    plan
}

pub fn plan_text(plan: &Plan, mode: Mode) -> String {
    let mut out = String::new();
    if !plan.items.is_empty() {
        let action = match mode {
            Mode::Recycle => "move to the Recycle Bin",
            Mode::Permanent => "DELETE PERMANENTLY (cannot be undone)",
        };
        let _ = writeln!(
            out,
            "\nAbout to {action}: {} item(s), {}\n",
            plan.items.len(),
            human_size(plan.bytes())
        );
        for item in &plan.items {
            let f = &item.finding;
            let risk = if f.risk == Risk::Review {
                "  (REVIEW)"
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "  [{}] {:>9}  {:<16} {}{risk}",
                item.number,
                human_size(item.bytes),
                f.category.label(),
                f.path.display()
            );
            if f.keep_folder {
                let mut line = format!(
                    "Only what is inside ({} item(s)); the folder itself stays.",
                    item.targets.len()
                );
                if item.changed_inside > 0 {
                    let _ = write!(
                        line,
                        " {} item(s) changed after the scan are left alone.",
                        item.changed_inside
                    );
                }
                if item.blocked.count() > 0 {
                    let _ = write!(line, " Will be skipped: {}.", item.blocked.summary());
                }
                let _ = writeln!(out, "  {:>14}  {line}", "");
            }
            for note in &f.notes {
                let _ = writeln!(out, "  {:>14}  ! {note}", "");
            }
        }
    }
    if !plan.skipped.is_empty() {
        let _ = writeln!(out, "\nWill not be deleted:");
        for s in &plan.skipped {
            let _ = writeln!(out, "  [{}] {}", s.number, s.path.display());
            let _ = writeln!(out, "       {}", s.reason);
        }
    }
    if mode == Mode::Recycle && !plan.items.is_empty() {
        let _ = writeln!(
            out,
            "\nIf something is too big for the Recycle Bin, Windows will ask before deleting it permanently."
        );
    }
    out
}

// ---------------------------------------------------------------------------
// Deleting
// ---------------------------------------------------------------------------

/// Each lookup is slow, and this many files is plenty to name the programs.
const MAX_PROGRAM_LOOKUPS: usize = 100;

/// Files that could not be removed, by reason.
#[derive(Debug, Clone, Default)]
pub struct Problems {
    pub in_use: u64,
    pub denied: u64,
    pub other: u64,
    /// Names of the programs using the files, where Windows can tell.
    pub programs: BTreeSet<String>,
    /// Files in use whose programs were not looked up yet.
    unnamed: Vec<PathBuf>,
    pub examples: Vec<String>,
}

impl Problems {
    pub fn count(&self) -> u64 {
        self.in_use + self.denied + self.other
    }

    fn add(&mut self, path: &Path, e: &io::Error) {
        let what = match e.raw_os_error() {
            // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
            Some(32) | Some(33) => {
                self.in_use += 1;
                if self.unnamed.len() < MAX_PROGRAM_LOOKUPS && path.is_file() {
                    self.unnamed.push(path.to_path_buf());
                }
                "in use by a program".to_string()
            }
            // ERROR_ACCESS_DENIED
            Some(5) => {
                self.denied += 1;
                "access denied (may need administrator access)".to_string()
            }
            _ => {
                self.other += 1;
                e.to_string()
            }
        };
        self.push_example(format!("{}: {what}", path.display()));
    }

    /// Finds out which programs use the files. Slow, so call it once, after adding them all.
    fn name_programs(&mut self) {
        let files = std::mem::take(&mut self.unnamed);
        self.programs.extend(win::programs_using(&files));
    }

    fn add_other(&mut self, text: String) {
        self.other += 1;
        self.push_example(text);
    }

    fn push_example(&mut self, text: String) {
        if self.examples.len() < 3 {
            self.examples.push(text);
        }
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.in_use > 0 {
            let mut part = format!("{} in use", self.in_use);
            if !self.programs.is_empty() {
                let names: Vec<&str> = self.programs.iter().map(String::as_str).collect();
                let _ = write!(part, " by {}", names.join(", "));
            }
            parts.push(part);
        }
        if self.denied > 0 {
            parts.push(format!("{} need administrator access", self.denied));
        }
        if self.other > 0 {
            parts.push(format!("{} other problem(s)", self.other));
        }
        parts.join(", ")
    }
}

const DELETE: u32 = 0x0001_0000;
const FILE_WRITE_DATA: u32 = 0x0002;
const FILE_READ_ATTRIBUTES: u32 = 0x0080;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
const ERROR_SHARING_VIOLATION: i32 = 32;

/// Opens `path` for deleting, sharing it with no one. Fails if any program has it open
/// (in use) or if we may not delete it (access denied). Never follows links.
fn open_exclusive(path: &Path) -> io::Result<()> {
    OpenOptions::new()
        .access_mode(DELETE | FILE_READ_ATTRIBUTES)
        .share_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map(drop)
}

/// Fails if `path` is a program or DLL that is running or loaded. Windows closes the file
/// after loading it, so `open_exclusive` works, but deleting it would still be refused.
/// Opening for writing does show it; nothing is written.
fn check_not_loaded(path: &Path) -> io::Result<()> {
    let mut magic = [0u8; 2];
    let is_program = fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && &magic == b"MZ";
    if !is_program {
        return Ok(());
    }
    match OpenOptions::new()
        .access_mode(FILE_WRITE_DATA)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => Err(e),
        // Not being allowed to write (such as a read-only file) says nothing about deleting.
        _ => Ok(()),
    }
}

/// Counts what under `root` is in use or may not be deleted. Nothing is changed.
pub fn blockers(root: &Path, problems: &mut Problems) -> u64 {
    let before = problems.count();
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        if let Err(e) = open_exclusive(&path) {
            if e.kind() != io::ErrorKind::NotFound {
                problems.add(&path, &e);
            }
            continue;
        }
        let Ok(m) = fs::symlink_metadata(&path) else {
            continue;
        };
        if m.is_dir() && !m.file_type().is_symlink() {
            match fs::read_dir(&path) {
                // Collect first, so our own folder handle is closed before checking inside.
                Ok(rd) => stack.extend(rd.flatten().map(|e| e.path()).collect::<Vec<_>>()),
                Err(e) => problems.add(&path, &e),
            }
        } else if m.is_file() {
            if let Err(e) = check_not_loaded(&path) {
                problems.add(&path, &e);
            }
        }
    }
    problems.count() - before
}

fn clear_readonly(path: &Path, m: &fs::Metadata) {
    if m.file_attributes() & FILE_ATTRIBUTE_READONLY != 0 {
        let mut p = m.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        let _ = fs::set_permissions(path, p);
    }
}

/// Deletes `path` permanently. Links inside are removed as links; what they point to is
/// never touched. Returns false if anything could not be removed.
pub fn remove_tree(path: &Path, problems: &mut Problems) -> bool {
    let Ok(m) = fs::symlink_metadata(path) else {
        return true; // Already gone.
    };
    let ft = m.file_type();
    let result = if ft.is_symlink() {
        // A junction or folder link is removed like an empty folder; its target stays.
        if ft.is_symlink_dir() {
            fs::remove_dir(path)
        } else {
            fs::remove_file(path)
        }
    } else if m.is_dir() {
        let children: Vec<PathBuf> = match fs::read_dir(path) {
            Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
            Err(e) => {
                problems.add(path, &e);
                return false;
            }
        };
        let mut all_ok = true;
        for child in children {
            all_ok &= remove_tree(&child, problems);
        }
        if !all_ok {
            return false; // The folder can't be empty; its children already reported why.
        }
        clear_readonly(path, &m);
        fs::remove_dir(path)
    } else {
        clear_readonly(path, &m);
        fs::remove_file(path)
    };
    match result {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => true,
        Err(e) => {
            problems.add(path, &e);
            false
        }
    }
}

#[derive(Debug, Clone)]
pub struct ItemResult {
    pub number: usize,
    pub category: Category,
    pub path: PathBuf,
    /// Size of what was attempted, measured just before deleting.
    pub before: u64,
    /// Size really gone afterwards (measured, not assumed).
    pub removed: u64,
    /// Targets still on disk afterwards.
    pub left: usize,
    /// Targets left whole because something in them can't go.
    pub blocked: usize,
    /// Only what is inside was to go (Temp, crash dump folders).
    pub keep_folder: bool,
    pub problems: Problems,
    pub declined: bool,
}

impl ItemResult {
    pub fn complete(&self) -> bool {
        self.left == 0 && self.problems.count() == 0 && !self.declined
    }

    /// A kept folder such as Temp where everything went except what programs are using now.
    /// That is as clean as it can be, so it counts as done.
    pub fn only_in_use_left(&self) -> bool {
        self.keep_folder
            && self.removed > 0
            && self.problems.in_use > 0
            && self.problems.count() == self.problems.in_use
            && self.left == self.blocked
            && !self.declined
    }

    pub fn done(&self) -> bool {
        self.complete() || self.only_in_use_left()
    }
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub mode: Mode,
    pub results: Vec<ItemResult>,
    pub skipped: Vec<Skipped>,
    /// Free space per drive, before and after (permanent mode only).
    pub free_space: Vec<(PathBuf, u64, u64)>,
}

impl Outcome {
    pub fn removed(&self) -> u64 {
        self.results.iter().map(|r| r.removed).sum()
    }

    pub fn all_done(&self) -> bool {
        self.skipped.is_empty() && self.results.iter().all(ItemResult::done)
    }
}

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

fn size_of(p: &Path) -> u64 {
    if exists(p) {
        walk::dir_stats(p).bytes
    } else {
        0
    }
}

fn delete_item(item: &PlanItem, env: &Env, keys: &[PathBuf], mode: Mode) -> ItemResult {
    let f = &item.finding;
    let mut res = ItemResult {
        number: item.number,
        category: f.category,
        path: f.path.clone(),
        before: 0,
        removed: 0,
        left: 0,
        blocked: 0,
        keep_folder: f.keep_folder,
        problems: item.blocked.clone(),
        declined: false,
    };

    // Final checks, right before acting.
    let mut ready = Vec::new();
    for t in &item.targets {
        if !exists(t) {
            continue; // Gone already: nothing to do.
        }
        if let Some(reason) = refuse_reason(t, env, keys, false) {
            res.problems
                .add_other(format!("{}: not deleted. {reason}", t.display()));
            continue;
        }
        if blockers(t, &mut res.problems) > 0 {
            res.blocked += 1;
            continue; // Skip the whole target rather than leave it half deleted.
        }
        res.before += size_of(t);
        ready.push(t.clone());
    }

    match mode {
        Mode::Recycle => match win::recycle(&ready) {
            RecycleResult::Done => {}
            RecycleResult::UserDeclined => res.declined = true,
            RecycleResult::Failed(_) => {
                // Try one by one, so one bad item doesn't stop the rest.
                for t in ready.iter().filter(|t| exists(t)) {
                    match win::recycle(std::slice::from_ref(t)) {
                        RecycleResult::Done => {}
                        RecycleResult::UserDeclined => res.declined = true,
                        RecycleResult::Failed(code) => res.problems.add_other(format!(
                            "{}: Windows could not move it to the Recycle Bin (code {code:#x}).",
                            t.display()
                        )),
                    }
                }
            }
        },
        Mode::Permanent => {
            for t in &ready {
                remove_tree(t, &mut res.problems);
            }
        }
    }

    res.problems.name_programs();
    let remaining: u64 = ready.iter().map(|t| size_of(t)).sum();
    res.removed = res.before.saturating_sub(remaining);
    res.left = item.targets.iter().filter(|t| exists(t)).count();
    res
}

/// Deletes everything in the plan, writing one log line per item.
pub fn execute(
    plan: &Plan,
    env: &Env,
    mode: Mode,
    log: &mut dyn io::Write,
    progress: &mut dyn FnMut(&str),
) -> Outcome {
    let keys = key_folders(env);
    let mut drives: BTreeMap<PathBuf, u64> = BTreeMap::new();
    if mode == Mode::Permanent {
        for item in &plan.items {
            if let Some(d) = win::drive_of(&item.finding.path) {
                if let Some(free) = win::free_space(&d) {
                    drives.entry(d).or_insert(free);
                }
            }
        }
    }

    let action = match mode {
        Mode::Recycle => "recycled",
        Mode::Permanent => "deleted",
    };
    let _ = writeln!(
        log,
        "--- {} PC Clean {} ({}) ---",
        win::local_time(),
        env!("CARGO_PKG_VERSION"),
        match mode {
            Mode::Recycle => "to Recycle Bin",
            Mode::Permanent => "permanent",
        }
    );

    let mut results = Vec::new();
    for item in &plan.items {
        progress(&format!("Deleting {}", item.finding.path.display()));
        let r = delete_item(item, env, &keys, mode);
        let status = if r.done() {
            action.to_string()
        } else if r.removed > 0 {
            format!("partly {action}")
        } else {
            "not deleted".to_string()
        };
        let mut extra = r.problems.summary();
        if r.declined {
            if !extra.is_empty() {
                extra.push_str(", ");
            }
            extra.push_str("you chose not to delete permanently");
        }
        let _ = writeln!(
            log,
            "{}  {:<16} {:>9}  {:<16} {}{}",
            win::local_time(),
            status,
            human_size(r.removed),
            r.category.label(),
            r.path.display(),
            if extra.is_empty() {
                String::new()
            } else {
                format!("  ({extra})")
            }
        );
        results.push(r);
    }
    for s in &plan.skipped {
        let _ = writeln!(
            log,
            "{}  {:<16} {:>9}  {:<16} {}  ({})",
            win::local_time(),
            "skipped",
            "",
            "",
            s.path.display(),
            s.reason
        );
    }
    let _ = log.flush();

    let free_space = drives
        .into_iter()
        .filter_map(|(d, before)| win::free_space(&d).map(|after| (d, before, after)))
        .collect();
    Outcome {
        mode,
        results,
        skipped: plan.skipped.clone(),
        free_space,
    }
}

pub fn outcome_text(o: &Outcome, log_path: &Path) -> String {
    let mut out = String::new();
    let (done_word, total_word) = match o.mode {
        Mode::Recycle => ("Moved to the Recycle Bin", "Moved to the Recycle Bin"),
        Mode::Permanent => ("Deleted permanently", "Freed"),
    };

    let done: Vec<&ItemResult> = o.results.iter().filter(|r| r.done()).collect();
    let partial: Vec<&ItemResult> = o.results.iter().filter(|r| !r.done()).collect();

    if !done.is_empty() {
        let _ = writeln!(out, "\n{done_word}:");
        for r in &done {
            let _ = writeln!(
                out,
                "  [{}] {:>9}  {}",
                r.number,
                human_size(r.removed),
                r.path.display()
            );
            if r.problems.count() > 0 {
                let _ = writeln!(out, "       Skipped: {}.", r.problems.summary());
            }
        }
    }
    if !partial.is_empty() {
        let _ = writeln!(out, "\nNot fully deleted:");
        for r in &partial {
            let _ = writeln!(
                out,
                "  [{}] {:>9} of {}  {}",
                r.number,
                human_size(r.removed),
                human_size(r.before),
                r.path.display()
            );
            if r.problems.count() > 0 {
                let _ = writeln!(out, "       Left alone: {}.", r.problems.summary());
                for e in &r.problems.examples {
                    let _ = writeln!(out, "       - {e}");
                }
                if r.problems.in_use > 0 {
                    let _ = writeln!(
                        out,
                        "       Close the program using them and run the same command again."
                    );
                }
            }
            if r.declined {
                let _ = writeln!(
                    out,
                    "       Too big for the Recycle Bin, and you chose not to delete it permanently."
                );
            }
        }
    }
    if !o.skipped.is_empty() {
        let _ = writeln!(out, "\nSkipped:");
        for s in &o.skipped {
            let _ = writeln!(out, "  [{}] {}  - {}", s.number, s.path.display(), s.reason);
        }
    }

    let _ = writeln!(out, "\n{total_word}: {}", human_size(o.removed()));
    if o.mode == Mode::Recycle && o.removed() > 0 {
        let _ = writeln!(
            out,
            "The space is freed when you empty the Recycle Bin. Until then you can restore anything from it."
        );
    }
    for (d, before, after) in &o.free_space {
        let change = *after as i128 - *before as i128;
        let sign = if change >= 0 { "+" } else { "-" };
        let _ = writeln!(
            out,
            "Free space on {}: {} -> {} ({sign}{}; other programs also change this)",
            d.display(),
            human_size(*before),
            human_size(*after),
            human_size(change.unsigned_abs() as u64)
        );
    }
    let _ = writeln!(out, "Log: {}", log_path.display());
    out
}
