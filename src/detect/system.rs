//! Known locations: NVIDIA installer files, temp files, crash dumps and caches.

use super::finding;
use crate::env::Env;
use crate::model::{Category, Finding, Risk};
use crate::walk::{self, DirStats};
use std::path::Path;

fn add(out: &mut Vec<Finding>, category: Category, risk: Risk, path: &Path, why: &str) {
    if !path.is_dir() {
        return;
    }
    let stats = walk::dir_stats(path);
    if stats.bytes > 0 || stats.unreadable > 0 {
        out.push(finding(category, risk, path, &stats, why));
    }
}

pub fn nvidia(env: &Env) -> Vec<Finding> {
    let mut out = Vec::new();
    let why =
        "Downloaded NVIDIA driver installer and its unpacked setup files. The installed driver \
               does not need them; NVIDIA App downloads new ones for the next update.";
    let nv = env.program_data.join("NVIDIA Corporation");
    add(
        &mut out,
        Category::NvidiaInstaller,
        Risk::Safe,
        &nv.join(r"NVIDIA App\UpdateFramework\ota-artifacts"),
        why,
    );
    add(
        &mut out,
        Category::NvidiaInstaller,
        Risk::Safe,
        &nv.join("Downloader"),
        why,
    );
    // NVIDIA App keeps using these two folders: empty them, keep the folders.
    for f in &mut out {
        f.keep_folder = true;
    }
    // Older drivers unpack to <drive>:\NVIDIA\DisplayDriver.
    for drive in &env.fixed_drives {
        let old = drive.join("NVIDIA");
        if old.join("DisplayDriver").is_dir() {
            add(
                &mut out,
                Category::NvidiaInstaller,
                Risk::Safe,
                &old,
                "Unpacked files from an old NVIDIA driver install.",
            );
        }
    }
    out
}

pub fn temp_and_dumps(env: &Env) -> Vec<Finding> {
    let mut out = Vec::new();
    let temp_why =
        "Temporary files. Apps recreate what they need; files still in use will be skipped.";
    add(
        &mut out,
        Category::TempFiles,
        Risk::Safe,
        &env.temp,
        temp_why,
    );
    add(
        &mut out,
        Category::TempFiles,
        Risk::Safe,
        &env.windir.join("Temp"),
        temp_why,
    );

    let dump_why = "Crash reports. Only useful when reporting a crash to the app's developer.";
    add(
        &mut out,
        Category::CrashDumps,
        Risk::Safe,
        &env.local_appdata.join("CrashDumps"),
        dump_why,
    );
    let wer = env.program_data.join(r"Microsoft\Windows\WER");
    add(
        &mut out,
        Category::CrashDumps,
        Risk::Safe,
        &wer.join("ReportArchive"),
        dump_why,
    );
    add(
        &mut out,
        Category::CrashDumps,
        Risk::Safe,
        &wer.join("ReportQueue"),
        dump_why,
    );
    // Apps that keep their own crash dumps, such as ProgramData\AntiCheatExpert\CrashDumps.
    for dir in walk::subdirs(&env.program_data) {
        add(
            &mut out,
            Category::CrashDumps,
            Risk::Safe,
            &dir.join("CrashDumps"),
            dump_why,
        );
    }
    // Windows and apps expect these folders to exist: empty them, keep the folders.
    for f in &mut out {
        f.keep_folder = true;
    }
    out
}

/// Caches that are rebuilt on use. Shown so the user knows they are not worth clearing.
pub fn caches(env: &Env) -> Vec<Finding> {
    let mut out = Vec::new();
    let shader_why = "Graphics shader cache. Games rebuild it, and may stutter while they do. Not worth clearing.";
    add(
        &mut out,
        Category::Cache,
        Risk::InfoOnly,
        &env.local_appdata.join("D3DSCache"),
        shader_why,
    );
    add(
        &mut out,
        Category::Cache,
        Risk::InfoOnly,
        &env.local_appdata.join(r"NVIDIA\DXCache"),
        shader_why,
    );
    add(
        &mut out,
        Category::Cache,
        Risk::InfoOnly,
        &env.local_appdata.join(r"NVIDIA\GLCache"),
        shader_why,
    );

    // Thumbnail cache: only the thumbcache_*.db files in the Explorer folder.
    let explorer = env.local_appdata.join(r"Microsoft\Windows\Explorer");
    let mut stats = DirStats::default();
    for file in walk::files_in(&explorer) {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name.starts_with("thumbcache_") && name.ends_with(".db") {
            let s = walk::dir_stats(&file);
            stats.bytes += s.bytes;
            stats.files += s.files;
            stats.newest = stats.newest.max(s.newest);
        }
    }
    if stats.bytes > 0 {
        out.push(finding(
            Category::Cache,
            Risk::InfoOnly,
            &explorer,
            &stats,
            "Thumbnail cache (thumbcache_*.db). Only clear it if previews look wrong.",
        ));
    }
    out
}
