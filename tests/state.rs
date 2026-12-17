//! The data folder is `%LOCALAPPDATA%\PC Clean\data`. Older locations are moved there once,
//! keeping the log and scan. Runs in its own process because it changes `LOCALAPPDATA`.

use gie_clean::state;
use std::fs;
use std::path::Path;

fn fresh(base: &Path) {
    for d in ["gie-clean", "PC Clean"] {
        let _ = fs::remove_dir_all(base.join(d));
    }
}

#[test]
fn old_locations_are_moved_once_and_never_overwritten() {
    let tmp = tempfile::Builder::new()
        .prefix("gie-clean-test-")
        .tempdir()
        .unwrap();
    let base = tmp.path();
    std::env::remove_var("GIE_CLEAN_HOME");
    std::env::set_var("LOCALAPPDATA", base);
    let data = base.join(r"PC Clean\data");
    assert_eq!(state::dir(), data);

    // Nothing to move.
    assert!(!state::move_old_dir().unwrap());
    assert!(!data.exists());

    // 1. The pre-0.3 folder is moved whole.
    let old = base.join("gie-clean");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("deletions.log"), "old log\n").unwrap();
    fs::write(old.join("last-scan.json"), "{}").unwrap();
    assert!(state::move_old_dir().unwrap());
    assert!(!old.exists());
    assert_eq!(fs::read_to_string(state::log_file()).unwrap(), "old log\n");
    assert!(state::scan_file().exists());
    // Calling it again changes nothing.
    assert!(!state::move_old_dir().unwrap());

    // 2. Files lying directly in PC Clean (early 0.3) go into data; program files stay.
    fresh(base);
    let app = base.join("PC Clean");
    fs::create_dir_all(&app).unwrap();
    fs::write(app.join("deletions.log"), "flat log\n").unwrap();
    fs::write(app.join("PCClean.exe"), "program").unwrap();
    assert!(state::move_old_dir().unwrap());
    assert_eq!(fs::read_to_string(state::log_file()).unwrap(), "flat log\n");
    assert!(!app.join("deletions.log").exists());
    assert!(app.join("PCClean.exe").exists());
    assert!(!state::scan_file().exists());

    // 3. Once data exists, older copies are left alone, never merged or overwritten.
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("deletions.log"), "older log\n").unwrap();
    assert!(!state::move_old_dir().unwrap());
    assert_eq!(fs::read_to_string(state::log_file()).unwrap(), "flat log\n");
    assert_eq!(
        fs::read_to_string(old.join("deletions.log")).unwrap(),
        "older log\n"
    );

    // Tests that set GIE_CLEAN_HOME never touch LOCALAPPDATA.
    std::env::set_var("GIE_CLEAN_HOME", base.join("home"));
    assert!(!state::move_old_dir().unwrap());
    assert_eq!(state::dir(), base.join("home"));
}
