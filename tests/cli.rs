//! Runs the real pc-clean.exe against a fake PC. `GIE_CLEAN_TEST_ENV` points it at the
//! fake folders and `GIE_CLEAN_HOME` keeps its scan and log inside the test folder.

mod common;

use common::*;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

struct Cli {
    pc: FakePc,
}

impl Cli {
    fn new() -> Self {
        let pc = fake_pc();
        let env_file = pc.root.join("test-env.json");
        std::fs::write(&env_file, serde_json::to_string(&pc.env).unwrap()).unwrap();
        settle();
        Cli { pc }
    }

    fn home(&self) -> std::path::PathBuf {
        self.pc.root.join("gie-home")
    }

    /// Runs pc-clean with `args`, typing `input` at its question.
    fn run(&self, args: &[&str], input: &str) -> (i32, String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_pc-clean"))
            .args(args)
            .env("GIE_CLEAN_TEST_ENV", self.pc.root.join("test-env.json"))
            .env("GIE_CLEAN_HOME", self.home())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let Output {
            status,
            stdout,
            stderr,
        } = child.wait_with_output().unwrap();
        (
            status.code().unwrap_or(-1),
            String::from_utf8_lossy(&stdout).into_owned(),
            String::from_utf8_lossy(&stderr).into_owned(),
        )
    }

    /// The fake PC's files, leaving out PC Clean's own scan and log.
    fn files(&self) -> Vec<std::path::PathBuf> {
        snapshot(&self.pc.root)
            .into_keys()
            .filter(|p| !p.starts_with(self.home()))
            .collect()
    }
}

fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

#[test]
fn clean_before_any_scan_asks_for_a_scan() {
    let cli = Cli::new();
    let (code, _, err) = cli.run(&["clean", "1"], "yes\n");
    assert_eq!(code, 1);
    assert!(err.contains("Run `pc-clean scan` first"));
}

#[test]
fn bad_commands_and_options_are_refused() {
    let cli = Cli::new();
    assert_eq!(cli.run(&["scan", "--fast"], "").0, 2);
    assert_eq!(cli.run(&["wipe"], "").0, 2);
    assert_eq!(cli.run(&["clean"], "").0, 2);
    assert_eq!(cli.run(&["clean", "1", "--force"], "").0, 2);
}

#[test]
fn scan_then_cancel_then_clean_safe_items() {
    let cli = Cli::new();
    let installer = cli
        .pc
        .env
        .downloads
        .join(r"Programs\SilverPalace_1.2.8_2345.exe");
    let mystery = cli
        .pc
        .env
        .downloads
        .join(r"Programs\setup_mystery_game_1.0.exe");
    let temp_file = cli.pc.env.temp.join("tmp1.tmp");

    // Scan: numbered items, saved for later.
    let (code, out, _) = cli.run(&["scan", "--quick"], "");
    assert_eq!(code, 0);
    assert!(out.contains("[1]") && out.contains("pc-clean clean 1 3"));
    assert!(cli.home().join("last-scan.json").exists());

    let before = cli.files();

    // Answering anything but "yes", or nothing at all, deletes nothing.
    for answer in ["no\n", "y\n", ""] {
        let (code, out, _) = cli.run(&["clean", "safe"], answer);
        assert_eq!(code, 0);
        assert!(out.contains("About to move"));
        assert!(out.contains("Cancelled. Nothing was deleted."));
    }
    // Numbers that don't exist are refused before anything else happens.
    let (code, _, err) = cli.run(&["clean", "999"], "yes\n");
    assert_eq!(code, 2);
    assert!(err.contains("There is no item 999"));
    assert_eq!(before, cli.files());
    assert!(!cli.home().join("deletions.log").exists());

    // Now for real: every SAFE item, permanently.
    let (code, out, err) = cli.run(&["clean", "safe", "--permanent"], "yes\n");
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("DELETE PERMANENTLY"));
    assert!(out.contains("Deleted permanently:"));
    assert!(!exists(&installer));
    assert!(!exists(&temp_file));
    assert!(cli.pc.env.temp.is_dir(), "Temp itself stays");
    assert!(exists(&mystery), "REVIEW items are not part of \"safe\"");

    // The log records it, and `log` shows it.
    let log = std::fs::read_to_string(cli.home().join("deletions.log")).unwrap();
    assert!(log.contains("SilverPalace_1.2.8_2345.exe"));
    assert!(log.contains("(permanent)"));
    let (code, out, _) = cli.run(&["log"], "");
    assert_eq!(code, 0);
    assert!(out.contains("SilverPalace_1.2.8_2345.exe"));

    // Running it again finds nothing left to do, and says so.
    let (code, out, _) = cli.run(&["clean", "safe", "--permanent"], "yes\n");
    assert_eq!(code, 1);
    assert!(out.contains("Already gone."));
    assert!(out.contains("Nothing to delete."));
}

#[test]
fn review_items_go_to_the_recycle_bin_by_number() {
    let cli = Cli::new();
    let mystery = cli
        .pc
        .env
        .downloads
        .join(r"Programs\setup_mystery_game_1.0.exe");
    let (_, out, _) = cli.run(&["scan", "--quick"], "");
    // Find the number printed next to the mystery installer.
    let line = out
        .lines()
        .find(|l| l.contains("setup_mystery_game_1.0.exe"))
        .unwrap();
    let number = line
        .trim()
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap()
        .to_string();

    let (code, out, _) = cli.run(&["clean", &number], "yes\n");
    let in_bin = recycled_under(&cli.pc.root);
    purge_recycled(&cli.pc.root);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("(REVIEW)"));
    assert!(out.contains("Moved to the Recycle Bin:"));
    assert!(!exists(&mystery));
    assert!(in_bin.iter().any(|(_, p)| *p == mystery));
}
