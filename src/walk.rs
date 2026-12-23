//! Read-only filesystem walking.
//!
//! Safety rule: never follow symlinks or junctions. On Windows, Rust's
//! `FileType::is_symlink` is true for both, so the same file is never counted
//! twice (for example through `C:\Users\All Users` -> `C:\ProgramData`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::SystemTime;

#[derive(Debug, Default, Clone, Copy)]
pub struct DirStats {
    pub bytes: u64,
    pub files: u64,
    pub unreadable: u64,
    pub skipped_links: u64,
    pub newest: Option<SystemTime>,
}

impl DirStats {
    pub fn last_changed_days(&self) -> Option<u64> {
        let newest = self.newest?;
        let age = SystemTime::now().duration_since(newest).unwrap_or_default();
        Some(age.as_secs() / 86_400)
    }
}

impl DirStats {
    /// Adds what was found in another folder.
    pub fn add(&mut self, other: &DirStats) {
        self.bytes += other.bytes;
        self.files += other.files;
        self.unreadable += other.unreadable;
        self.skipped_links += other.skipped_links;
        self.newest = self.newest.max(other.newest);
    }
}

fn note_time(stats: &mut DirStats, meta: &fs::Metadata) {
    if let Ok(t) = meta.modified() {
        if stats.newest.is_none_or(|n| t > n) {
            stats.newest = Some(t);
        }
    }
}

/// Size of everything under `root`, without following links.
pub fn dir_stats(root: &Path) -> DirStats {
    let mut s = DirStats::default();
    match fs::symlink_metadata(root) {
        Err(_) => {
            s.unreadable += 1;
            return s;
        }
        Ok(m) if m.file_type().is_symlink() => {
            s.skipped_links += 1;
            return s;
        }
        Ok(m) if m.is_file() => {
            s.bytes = m.len();
            s.files = 1;
            note_time(&mut s, &m);
            return s;
        }
        Ok(_) => {}
    }

    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => {
                s.unreadable += 1;
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                s.unreadable += 1;
                continue;
            };
            let Ok(ft) = entry.file_type() else {
                s.unreadable += 1;
                continue;
            };
            if ft.is_symlink() {
                s.skipped_links += 1;
            } else if ft.is_dir() {
                stack.push(entry.path());
            } else {
                match entry.metadata() {
                    Ok(m) => {
                        s.bytes += m.len();
                        s.files += 1;
                        note_time(&mut s, &m);
                    }
                    Err(_) => s.unreadable += 1,
                }
            }
        }
    }
    s
}

/// Size of each folder in `roots`, and of each of its immediate subfolders. Gives the same
/// totals as `dir_stats`, but reads each folder once and measures several at a time.
/// `progress` gets each folder as its measuring finishes.
pub fn dir_stats_many(
    roots: &[PathBuf],
    progress: &mut dyn FnMut(&Path),
) -> Vec<(DirStats, Vec<(PathBuf, DirStats)>)> {
    // Split two levels down, so one huge folder (such as AppData\Local) is shared out too.
    // A job is a folder to measure, with the root and the subfolder it counts towards.
    let mut out: Vec<(DirStats, Vec<(PathBuf, DirStats)>)> = Vec::new();
    let mut jobs: Vec<(usize, usize, PathBuf)> = Vec::new();
    for (r, root) in roots.iter().enumerate() {
        let (mut total, subs) = shallow_stats(root);
        let mut inside = Vec::new();
        for (s, sub) in subs.into_iter().enumerate() {
            let (stats, deeper) = shallow_stats(&sub);
            total.add(&stats);
            jobs.extend(deeper.into_iter().map(|d| (r, s, d)));
            inside.push((sub, stats));
        }
        out.push((total, inside));
    }

    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(8);
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (send, next, jobs) = (send.clone(), &next, &jobs);
            scope.spawn(move || {
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let _ = send.send((job, dir_stats(&job.2)));
                }
            });
        }
        drop(send); // So the loop below ends when the last thread does.
        for ((r, s, dir), stats) in receive {
            out[*r].0.add(&stats);
            out[*r].1[*s].1.add(&stats);
            progress(dir);
        }
    });
    out
}

/// Stats for only the files directly in `dir`, and its subfolders still to be measured.
fn shallow_stats(dir: &Path) -> (DirStats, Vec<PathBuf>) {
    let mut s = DirStats::default();
    let mut subs = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        s.unreadable += 1;
        return (s, subs);
    };
    for entry in entries {
        let Ok((entry, ft)) = entry.and_then(|e| e.file_type().map(|ft| (e, ft))) else {
            s.unreadable += 1;
            continue;
        };
        if ft.is_symlink() {
            s.skipped_links += 1;
        } else if ft.is_dir() {
            subs.push(entry.path());
        } else if let Ok(m) = entry.metadata() {
            s.bytes += m.len();
            s.files += 1;
            note_time(&mut s, &m);
        } else {
            s.unreadable += 1;
        }
    }
    (s, subs)
}

/// Immediate subfolders of `dir`, skipping links. Empty if unreadable.
pub fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| {
            e.file_type()
                .map(|t| t.is_dir() && !t.is_symlink())
                .unwrap_or(false)
        })
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// Immediate files of `dir`, skipping links.
pub fn files_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| {
            e.file_type()
                .map(|t| t.is_file() && !t.is_symlink())
                .unwrap_or(false)
        })
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// All files under `root` up to `max_depth` folders deep, skipping links.
pub fn files_recursive(root: &Path, max_depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        out.extend(files_in(&dir));
        if depth < max_depth {
            for sub in subdirs(&dir) {
                stack.push((sub, depth + 1));
            }
        }
    }
    out.sort();
    out
}

/// Files that look personal: saves, screenshots or recordings.
#[derive(Debug, Default, Clone)]
pub struct PersonalFiles {
    pub count: u64,
    pub examples: Vec<String>,
}

const SAVE_DIRS: &[&str] = &[
    "save",
    "saves",
    "savegame",
    "savegames",
    "savedata",
    "saved games",
    "savedgames",
];
const SAVE_EXTS: &[&str] = &["sav", "save", "sl2", "ess"];
const MEDIA_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp", "mp4", "mkv"];
const MEDIA_DIR_HINTS: &[&str] = &["screenshot", "photo", "capture", "recording"];

/// Looks for save files and screenshots under `root`, by name only.
pub fn find_personal_files(root: &Path) -> PersonalFiles {
    let mut found = PersonalFiles::default();
    for file in files_recursive(root, 12) {
        let Ok(rel) = file.strip_prefix(root) else {
            continue;
        };
        let dirs: Vec<String> = rel
            .parent()
            .map(|p| {
                p.components()
                    .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        let name = rel
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let ext = rel
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        let is_save = SAVE_EXTS.contains(&ext.as_str())
            || dirs.iter().any(|d| SAVE_DIRS.contains(&d.as_str()))
            || name.contains("savegame");
        let is_media = MEDIA_EXTS.contains(&ext.as_str())
            && dirs
                .iter()
                .any(|d| MEDIA_DIR_HINTS.iter().any(|h| d.contains(h)));

        if is_save || is_media {
            found.count += 1;
            if found.examples.len() < 3 {
                found.examples.push(rel.display().to_string());
            }
        }
    }
    found
}

/// Lowercase letters and digits only: "Silver Palace" -> "silverpalace".
pub fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Splits on punctuation and on camelCase / letter-digit changes:
/// "BD2StarterSetup_1.0" -> ["bd", "2", "starter", "setup", "1", "0"].
pub fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev = None;
            continue;
        }
        if let Some(p) = prev {
            let boundary = (p.is_lowercase() && c.is_uppercase())
                || (p.is_alphabetic() && c.is_numeric())
                || (p.is_numeric() && c.is_alphabetic());
            if boundary && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        }
        cur.extend(c.to_lowercase());
        prev = Some(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}
