//! Scan tests against a fake PC built in a temporary folder. They never touch real user files.

mod common;

use common::*;
use gie_clean::model::{Category, Risk};
use gie_clean::scan::{scan, ScanOptions};

#[test]
fn recently_used_app_folders_are_not_leftovers() {
    let pc = fake_pc();
    let r = scan(
        &pc.env,
        &ScanOptions {
            quick: true,
            ..ScanOptions::default()
        },
        &mut |_| {},
    );
    // All fake folders changed today, so none count as leftovers with the real defaults.
    assert!(r
        .findings
        .iter()
        .all(|f| f.category != Category::AppLeftover));
}

#[test]
fn saves_are_flagged_even_when_only_the_folder_name_says_so() {
    let r = run(&fake_pc());
    let unknown = by_name(&r, "Unknown Studio").expect("listed when not recent");
    assert!(unknown.notes.iter().any(|n| n.contains("saves")));
    let emu = by_name(&r, "Goldberg SocialClub Emu Saves").expect("listed when not recent");
    assert!(emu
        .notes
        .iter()
        .any(|n| n.contains("name says it holds saves")));
}

#[test]
fn scan_changes_nothing() {
    let pc = fake_pc();
    let before = snapshot(&pc.root);
    run(&pc);
    assert_eq!(before, snapshot(&pc.root));
}

#[test]
fn installers_are_safe_only_when_their_app_is_installed() {
    let r = run(&fake_pc());
    let known = by_name(&r, "SilverPalace_1.2.8_2345.exe").expect("installer found");
    assert_eq!(
        (known.category, known.risk, known.bytes),
        (Category::UsedInstaller, Risk::Safe, 3000)
    );
    assert!(known.why.contains("Silver Palace"));

    let unknown = by_name(&r, "setup_mystery_game_1.0.exe").expect("unknown installer found");
    assert_eq!(unknown.risk, Risk::Review);
    assert!(by_name(&r, "notes.txt").is_none());
}

#[test]
fn steam_leftovers_found_but_installed_game_kept() {
    let r = run(&fake_pc());
    assert!(
        by_name(&r, "Crimson Desert").is_none(),
        "installed game must not be listed"
    );

    let old = by_name(&r, "Old Game").expect("leftover found");
    assert_eq!(
        (old.category, old.risk, old.bytes),
        (Category::SteamLeftover, Risk::Review, 4100)
    );
    assert!(
        old.notes.iter().any(|n| n.contains("saves")),
        "save file should be flagged"
    );

    let empty = by_name(&r, "Empty Game").expect("empty leftover found");
    assert_eq!(empty.risk, Risk::Safe);
}

#[test]
fn steam_backup_found_and_linked_to_installed_game() {
    let r = run(&fake_pc());
    let b = by_name(&r, "Crimson Desert Enhanced").expect("backup found");
    assert_eq!((b.category, b.risk), (Category::SteamBackup, Risk::Review));
    assert!(b.why.contains("installed through Steam"));
}

#[test]
fn nvidia_temp_and_dumps_found() {
    let r = run(&fake_pc());
    let nv = by_name(&r, "ota-artifacts").expect("nvidia found");
    assert_eq!((nv.risk, nv.bytes), (Risk::Safe, 7000));
    assert!(r
        .findings
        .iter()
        .any(|f| f.category == Category::TempFiles && f.bytes == 300));
    assert!(r
        .findings
        .iter()
        .any(|f| f.category == Category::CrashDumps && f.bytes == 200));
    let thumbs = r
        .findings
        .iter()
        .find(|f| f.category == Category::Cache)
        .expect("thumbnail cache");
    assert_eq!((thumbs.risk, thumbs.bytes), (Risk::InfoOnly, 400));
}

#[test]
fn junctions_are_never_followed() {
    let r = run(&fake_pc());
    let left = by_name(&r, "YostarJP").expect("leftover found");
    assert_eq!(
        left.bytes, 1500,
        "size must not include the junction's 50 KB target"
    );
    assert!(r
        .large_folders
        .iter()
        .all(|f| f.path.file_name().unwrap() != "All Users"));
}

#[test]
fn app_folders_of_installed_apps_are_not_leftovers() {
    let r = run(&fake_pc());
    assert!(by_name(&r, "Discord").is_none());
    assert!(
        by_name(&r, "Pearl Abyss").is_none(),
        "publisher of an installed game owns this"
    );
    let panana = by_name(&r, "PananaStudio").expect("uninstalled game's data found");
    assert!(panana.notes.iter().any(|n| n.contains("saves")));
}

#[test]
fn protected_folders_are_never_reported() {
    let pc = fake_pc();
    let r = run(&pc);
    let windir = pc.env.windir.to_string_lossy().to_lowercase();
    let temp = format!("{windir}\\temp");
    for f in r.findings.iter().chain(&r.large_folders) {
        let p = f.path.to_string_lossy().to_lowercase();
        assert!(
            !p.starts_with(&windir) || p.starts_with(&temp),
            "protected path listed: {p}"
        );
    }
    assert!(r
        .findings
        .iter()
        .any(|f| f.path.ends_with("Temp") && f.path.starts_with(&pc.env.windir)));
}

#[test]
fn quick_scan_skips_large_folders() {
    let pc = fake_pc();
    let r = scan(
        &pc.env,
        &ScanOptions {
            quick: true,
            ..opts()
        },
        &mut |_| {},
    );
    assert!(r.large_folders.is_empty());
    assert!(!r.findings.is_empty());
}

#[test]
fn measuring_many_folders_gives_the_same_sizes_as_one_by_one() {
    use gie_clean::walk;
    let pc = fake_pc(); // Has junctions, nested folders and empty ones.
    let mut roots = walk::subdirs(&pc.root);
    roots.extend(walk::subdirs(&pc.root.join("C")));
    roots.push(pc.root.join("missing"));
    let key = |s: walk::DirStats| (s.bytes, s.files, s.unreadable, s.skipped_links, s.newest);
    let mut seen = 0;
    let many = walk::dir_stats_many(&roots, &mut |_| seen += 1);
    assert!(seen > 0);
    assert_eq!(many.len(), roots.len());
    for (root, (total, inside)) in roots.iter().zip(many) {
        assert_eq!(key(total), key(walk::dir_stats(root)), "{}", root.display());
        let subs: Vec<_> = inside.iter().map(|(p, _)| p.clone()).collect();
        assert_eq!(subs.len(), walk::subdirs(root).len());
        for (sub, stats) in inside {
            assert_eq!(key(stats), key(walk::dir_stats(&sub)), "{}", sub.display());
        }
    }
}
