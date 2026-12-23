//! Deletion tests. Everything happens inside a fake PC in a temporary folder; Recycle Bin
//! tests remove their own items from the Recycle Bin afterwards.

mod common;

use common::*;
use gie_clean::clean::{self, Mode, Outcome, Plan};
use gie_clean::env::InstalledApp;
use gie_clean::model::{Category, Finding, Risk, ScanReport};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Like `snapshot`, but ignores folders' own times, which change when something inside is removed.
fn listing(root: &Path) -> BTreeMap<PathBuf, (u64, Option<SystemTime>)> {
    snapshot(root)
        .into_iter()
        .map(|(p, (size, time))| {
            let dir = fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir());
            (p, (size, if dir { None } else { time }))
        })
        .collect()
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

fn number_of(r: &ScanReport, name: &str) -> usize {
    by_name(r, name)
        .unwrap_or_else(|| panic!("{name} not in scan"))
        .number
        .unwrap_or_else(|| panic!("{name} has no number"))
}

/// Scans the settled fake PC, picks items by folder or file name, and checks them again.
fn plan_for(pc: &FakePc, names: &[&str]) -> (ScanReport, Plan) {
    let saved = run(pc);
    let picks: Vec<usize> = names.iter().map(|n| number_of(&saved, n)).collect();
    let fresh = run(pc);
    let plan = clean::prepare(&saved, &picks, &fresh, &pc.env);
    (saved, plan)
}

fn execute(pc: &FakePc, plan: &Plan, mode: Mode) -> (Outcome, String) {
    let mut log = Vec::new();
    let o = clean::execute(plan, &pc.env, mode, &mut log, &mut |_| {});
    (o, String::from_utf8(log).unwrap())
}

fn ready_pc() -> FakePc {
    let pc = fake_pc();
    settle();
    pc
}

fn local(pc: &FakePc, rel: &str) -> PathBuf {
    pc.env.local_appdata.join(rel)
}

fn installer(pc: &FakePc) -> PathBuf {
    pc.env
        .downloads
        .join(r"Programs\SilverPalace_1.2.8_2345.exe")
}

fn old_game(pc: &FakePc) -> PathBuf {
    pc.root.join(r"D\SteamLibrary\steamapps\common\Old Game")
}

/// Holds a file open with no sharing, like a running program would.
fn lock(path: &Path) -> fs::File {
    OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}

// --- Picking items ---------------------------------------------------------------

#[test]
fn scan_numbers_only_deletable_items_in_order() {
    let r = run(&fake_pc());
    let numbered: Vec<&Finding> = r.findings.iter().filter(|f| f.number.is_some()).collect();
    let numbers: Vec<usize> = numbered.iter().map(|f| f.number.unwrap()).collect();
    assert_eq!(numbers, (1..=numbered.len()).collect::<Vec<_>>());
    assert!(r
        .findings
        .iter()
        .all(|f| f.number.is_some() == (f.risk != Risk::InfoOnly)));
    assert!(r.large_folders.iter().all(|f| f.number.is_none()));
    assert!(r.scanned_at_ms > 0);
}

#[test]
fn selection_accepts_numbers_ranges_commas_and_safe() {
    let r = run(&fake_pc());
    let max = r.findings.iter().filter_map(|f| f.number).max().unwrap();
    assert!(max >= 5);
    assert_eq!(
        clean::parse_selection(&words("3 1,2 2-4 1"), &r).unwrap(),
        vec![1, 2, 3, 4]
    );
    let safe: Vec<usize> = r
        .findings
        .iter()
        .filter(|f| f.risk == Risk::Safe)
        .filter_map(|f| f.number)
        .collect();
    assert!(!safe.is_empty());
    assert_eq!(clean::parse_selection(&words("SAFE"), &r).unwrap(), safe);

    for bad in ["0", &format!("{}", max + 1), "4-2", "abc", "-1", "1-", ""] {
        assert!(
            clean::parse_selection(&words(bad), &r).is_err(),
            "\"{bad}\" should be refused"
        );
    }
}

#[test]
fn old_or_undated_scans_are_refused() {
    let mut r = ScanReport {
        scanned_at_ms: 1_000_000_000_000,
        ..Default::default()
    };
    let hour = 3_600_000;
    assert!(clean::check_scan_age(&r, r.scanned_at_ms + hour).is_ok());
    assert!(clean::check_scan_age(&r, r.scanned_at_ms + 25 * hour).is_err());
    assert!(clean::check_scan_age(&r, r.scanned_at_ms - hour).is_err());
    r.scanned_at_ms = 0;
    assert!(clean::check_scan_age(&r, hour).is_err());
}

// --- Checking again --------------------------------------------------------------

#[test]
fn preparing_changes_nothing() {
    let pc = ready_pc();
    let before = snapshot(&pc.root);
    let (_, plan) = plan_for(&pc, &["SilverPalace_1.2.8_2345.exe", "Old Game", "Temp"]);
    assert_eq!(plan.items.len(), 3);
    assert_eq!(before, snapshot(&pc.root));
}

#[test]
fn items_changed_after_the_scan_are_skipped() {
    let pc = ready_pc();
    let saved = run(&pc);
    let n = number_of(&saved, "SilverPalace_1.2.8_2345.exe");
    // Same size, new content: only the time shows the change.
    fs::write(installer(&pc), vec![b'y'; 3000]).unwrap();
    let plan = clean::prepare(&saved, &[n], &run(&pc), &pc.env);
    assert!(plan.items.is_empty());
    assert!(plan.skipped[0].reason.contains("changed after the scan"));
    assert!(installer(&pc).exists());
}

#[test]
fn items_no_longer_found_are_skipped() {
    let mut pc = ready_pc();
    let saved = run(&pc);
    let n = number_of(&saved, "YostarJP");
    // The user installs the app again after the scan, so it is no longer a leftover.
    pc.env.installed_apps.push(InstalledApp {
        name: "YostarJP Launcher".into(),
        ..Default::default()
    });
    let plan = clean::prepare(&saved, &[n], &run(&pc), &pc.env);
    assert!(plan.items.is_empty());
    assert!(plan.skipped[0].reason.contains("no longer lists it"));
}

/// A saved scan with one forged item, as if `last-scan.json` had been edited.
fn forged(path: &Path, keep_folder: bool) -> ScanReport {
    let f = Finding {
        number: Some(1),
        category: Category::AppLeftover,
        risk: Risk::Review,
        path: path.to_path_buf(),
        bytes: gie_clean::walk::dir_stats(path).bytes,
        unreadable: 0,
        last_changed_days: None,
        why: String::new(),
        notes: Vec::new(),
        keep_folder,
    };
    ScanReport {
        scanned_at_ms: gie_clean::scan::now_ms(),
        findings: vec![f],
        ..Default::default()
    }
}

#[test]
fn protected_main_and_linked_folders_are_refused_even_if_listed() {
    let pc = ready_pc();
    let all_users = pc.root.join(r"C\All Users"); // a junction
    let dangerous = [
        pc.env.windir.join("System32"),
        pc.env.local_appdata.clone(),
        pc.env.user_profile.clone(),
        pc.env.downloads.clone(),
        pc.root.join("C"), // a drive root
        pc.root.join(r"D\SteamLibrary\steamapps\common"),
        all_users,
    ];
    for path in dangerous {
        // Even when both the saved and the fresh scan list it.
        let saved = forged(&path, false);
        let plan = clean::prepare(&saved, &[1], &saved, &pc.env);
        assert!(plan.items.is_empty(), "{} was not refused", path.display());
        let (o, _) = execute(&pc, &plan, Mode::Permanent);
        assert_eq!(o.removed(), 0);
    }
    assert!(pc.env.windir.join(r"System32\big.dll").exists());
    assert!(pc.root.join(r"C\ProgramData").exists());
}

// --- Deleting --------------------------------------------------------------------

#[test]
fn only_picked_items_are_deleted_and_sizes_match() {
    let pc = ready_pc();
    let before = listing(&pc.root);
    let (_, plan) = plan_for(
        &pc,
        &["SilverPalace_1.2.8_2345.exe", "Old Game", "YostarJP"],
    );
    assert_eq!(plan.items.len(), 3);
    assert_eq!(plan.bytes(), 3000 + 4100 + 1500);

    let (o, log) = execute(&pc, &plan, Mode::Permanent);
    assert!(o.all_done(), "{o:#?}");
    assert_eq!(o.removed(), 3000 + 4100 + 1500);

    let gone = [installer(&pc), old_game(&pc), local(&pc, "YostarJP")];
    for g in &gone {
        assert!(!g.exists(), "{} still exists", g.display());
    }
    // Everything else is exactly as before.
    let mut expected = before;
    expected.retain(|p, _| !gone.iter().any(|g| p.starts_with(g)));
    assert_eq!(expected, listing(&pc.root));

    assert_eq!(log.lines().filter(|l| l.contains("deleted")).count(), 3);
    assert!(log.contains("Old Game"));
}

#[test]
fn junction_targets_survive_deleting_the_folder_holding_the_junction() {
    let pc = ready_pc();
    let (_, plan) = plan_for(&pc, &["YostarJP"]);
    let (o, _) = execute(&pc, &plan, Mode::Permanent);
    assert!(o.all_done());
    assert_eq!(
        o.removed(),
        1500,
        "the junction's 50 KB target is not counted"
    );
    assert!(!local(&pc, "YostarJP").exists());
    assert_eq!(
        fs::metadata(pc.root.join(r"big-target\huge.bin"))
            .unwrap()
            .len(),
        50_000
    );
}

#[test]
fn kept_folders_are_emptied_but_new_files_stay() {
    let pc = ready_pc();
    let temp = pc.env.temp.clone();
    let saved = run(&pc);
    let n = number_of(&saved, "Temp");
    // A program writes a new temp file after the scan.
    settle();
    fs::write(temp.join("new.tmp"), b"fresh").unwrap();
    let plan = clean::prepare(&saved, &[n], &run(&pc), &pc.env);
    assert_eq!(plan.items[0].changed_inside, 1);

    let (o, _) = execute(&pc, &plan, Mode::Permanent);
    assert!(o.all_done(), "{o:#?}");
    assert_eq!(o.removed(), 300);
    assert!(temp.is_dir(), "the Temp folder itself stays");
    assert!(!temp.join("tmp1.tmp").exists());
    assert!(temp.join("new.tmp").exists());
}

#[test]
fn files_in_use_are_left_alone() {
    let pc = ready_pc();
    let temp = pc.env.temp.clone();
    fs::write(temp.join("busy.tmp"), vec![b'b'; 50]).unwrap();
    let busy_save = old_game(&pc).join(r"Saved\SaveGames\slot1.sav");
    settle();
    let (_, plan) = plan_for(&pc, &["Old Game", "Temp"]);
    assert_eq!(plan.items.len(), 2);

    let _a = lock(&busy_save);
    let _b = lock(&temp.join("busy.tmp"));
    let (o, log) = execute(&pc, &plan, Mode::Permanent);
    assert!(!o.all_done());

    // A folder with a file in use is left whole, not half deleted.
    let game = o.results.iter().find(|r| r.path == old_game(&pc)).unwrap();
    assert_eq!((game.removed, game.problems.in_use), (0, 1));
    assert!(old_game(&pc).join("data.pak").exists());

    // In a kept folder, only the busy file stays.
    let t = o.results.iter().find(|r| r.path == temp).unwrap();
    assert_eq!((t.removed, t.problems.in_use), (300, 1));
    assert!(temp.join("busy.tmp").exists());
    assert!(!temp.join("tmp1.tmp").exists());

    assert!(log.contains("in use"));
    let text = clean::outcome_text(&o, Path::new("log.txt"));
    assert!(text.contains("Close the program using them"));
}

#[test]
fn files_in_use_in_a_kept_folder_are_known_before_confirming() {
    let pc = ready_pc();
    let temp = pc.env.temp.clone();
    fs::write(temp.join("busy.tmp"), vec![b'b'; 50]).unwrap();
    settle();
    let _busy = lock(&temp.join("busy.tmp"));
    let (_, plan) = plan_for(&pc, &["Temp"]);
    // The size promised leaves out what can't go, and says who is using it.
    assert_eq!(plan.bytes(), 300);
    assert_eq!(plan.items[0].blocked.in_use, 1);
    let me = std::env::current_exe().unwrap();
    let me = me.file_stem().unwrap().to_string_lossy();
    let users = &plan.items[0].blocked.programs;
    assert!(
        users.iter().any(|p| p.contains(&*me)),
        "{users:?} should name {me}"
    );

    let (o, log) = execute(&pc, &plan, Mode::Permanent);
    let r = &o.results[0];
    assert_eq!((r.removed, r.problems.in_use), (300, 1));
    assert!(r.only_in_use_left(), "{r:#?}");
    assert!(!log.contains("partly"), "{log}");
    assert!(log.contains("1 in use by"), "{log}");
    assert!(temp.join("busy.tmp").exists());

    // With only the busy file left, there is nothing to confirm.
    // (By path: Windows\Temp is now the bigger "Temp" of the two.)
    settle();
    let saved = run(&pc);
    let left = saved.findings.iter().find(|f| f.path == temp).unwrap();
    let plan = clean::prepare(&saved, &[left.number.unwrap()], &run(&pc), &pc.env);
    assert!(plan.items.is_empty());
    assert!(plan.skipped[0].reason.contains("in use by"));
}

/// Windows lets a loaded DLL be opened exclusively, but refuses to delete it.
#[test]
fn loaded_modules_count_as_in_use() {
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
        fn FreeLibrary(module: *mut std::ffi::c_void) -> i32;
    }
    let pc = ready_pc();
    let dll = old_game(&pc).join("plugin.node");
    let system = std::env::var("SystemRoot").unwrap();
    fs::copy(Path::new(&system).join(r"System32\version.dll"), &dll).unwrap();
    settle();
    let (_, plan) = plan_for(&pc, &["Old Game"]);
    let name: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `name` is NUL-terminated; the module is freed below.
    let module = unsafe { LoadLibraryW(name.as_ptr()) };
    assert!(!module.is_null());
    let (o, _) = execute(&pc, &plan, Mode::Permanent);
    unsafe { FreeLibrary(module) };

    let r = &o.results[0];
    assert_eq!((r.removed, r.problems.in_use), (0, 1), "{r:#?}");
    assert!(
        !r.only_in_use_left(),
        "a whole item left behind is not done"
    );
    assert!(old_game(&pc).join("data.pak").exists(), "left whole");
}

#[test]
fn read_only_files_are_deleted() {
    let pc = ready_pc();
    let pak = old_game(&pc).join("data.pak");
    let mut p = fs::metadata(&pak).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(&pak, p).unwrap();
    let (_, plan) = plan_for(&pc, &["Old Game"]);
    let (o, _) = execute(&pc, &plan, Mode::Permanent);
    assert!(o.all_done(), "{o:#?}");
    assert!(!old_game(&pc).exists());
}

#[test]
fn deleting_twice_is_harmless() {
    let pc = ready_pc();
    let (saved, plan) = plan_for(&pc, &["SilverPalace_1.2.8_2345.exe"]);
    let (o, _) = execute(&pc, &plan, Mode::Permanent);
    assert!(o.all_done());
    // The same command again, from the same saved scan.
    let n = number_of(&saved, "SilverPalace_1.2.8_2345.exe");
    let again = clean::prepare(&saved, &[n], &run(&pc), &pc.env);
    assert!(again.items.is_empty());
    assert_eq!(again.skipped[0].reason, "Already gone.");
}

#[test]
fn recycle_bin_keeps_items_restorable() {
    let pc = ready_pc();
    let before = listing(&pc.root);
    let (_, plan) = plan_for(&pc, &["SilverPalace_1.2.8_2345.exe", "YostarJP", "Temp"]);
    let (o, log) = execute(&pc, &plan, Mode::Recycle);
    let in_bin = recycled_under(&pc.root);
    purge_recycled(&pc.root); // Clean up before asserting, so a failure leaves nothing behind.

    assert!(o.all_done(), "{o:#?}");
    assert_eq!(o.removed(), 3000 + 1500 + 300);
    assert!(log.contains("recycled"));
    let originals: Vec<&PathBuf> = in_bin.iter().map(|(_, p)| p).collect();
    for p in [
        installer(&pc),
        local(&pc, "YostarJP"),
        pc.env.temp.join("tmp1.tmp"),
    ] {
        assert!(!p.exists());
        assert!(
            originals.iter().any(|o| **o == p),
            "{} not in Recycle Bin",
            p.display()
        );
    }
    assert!(pc.env.temp.is_dir());
    assert!(pc.root.join(r"big-target\huge.bin").exists());

    let gone = [
        installer(&pc),
        local(&pc, "YostarJP"),
        pc.env.temp.join("tmp1.tmp"),
    ];
    let mut expected = before;
    expected.retain(|p, _| !gone.iter().any(|g| p.starts_with(g)));
    assert_eq!(expected, listing(&pc.root));
}

#[test]
fn nothing_is_deleted_without_a_plan() {
    let pc = ready_pc();
    let before = snapshot(&pc.root);
    let (o, log) = execute(&pc, &Plan::default(), Mode::Permanent);
    assert_eq!(o.removed(), 0);
    assert!(o.results.is_empty());
    assert!(!log.contains("deleted"));
    assert_eq!(before, snapshot(&pc.root));
}
