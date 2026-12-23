//! PC Clean: the desktop window for gie-clean. Made by glg-nanikore.
//!
//! The window only shows results and asks. All scanning, checking and deleting is done by
//! the same library code the command line uses, so every safety check still applies:
//! a fresh re-check right before deleting, refusal of protected and main folders, items
//! in use left whole, the Recycle Bin by default, and a log line for every action.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod update;

use gie_clean::clean::{self, Mode};
use gie_clean::model::ScanReport;
use gie_clean::{env, scan, state};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// A re-check older than this must be repeated before deleting.
const PLAN_MAX_AGE: Duration = Duration::from_secs(10 * 60);

struct Pending {
    plan: clean::Plan,
    env: env::Env,
    made: Instant,
}

#[derive(Default)]
struct AppState {
    pending: Mutex<Option<Pending>>,
    busy: AtomicBool,
    /// Found by the last "Check for updates", waiting for the user to accept it.
    update: Mutex<Option<tauri_plugin_updater::Update>>,
}

/// Lets only one scan, check, clean or update run at a time.
struct BusyGuard<'a>(&'a AtomicBool);

impl<'a> BusyGuard<'a> {
    fn take(flag: &'a AtomicBool) -> Result<Self, String> {
        if flag.swap(true, Ordering::SeqCst) {
            Err("Something is already running. Wait for it to finish.".into())
        } else {
            Ok(BusyGuard(flag))
        }
    }
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn load_env() -> Result<env::Env, String> {
    // For testing only: run against a fake PC described in a JSON file.
    if let Some(p) = std::env::var_os("GIE_CLEAN_TEST_ENV").filter(|v| !v.is_empty()) {
        let text = std::fs::read_to_string(&p).map_err(|e| format!("Test setup: {e}"))?;
        return serde_json::from_str(&text).map_err(|e| format!("Test setup: {e}"));
    }
    Ok(env::discover())
}

/// Sends progress text to the window, at most about 12 times a second.
fn progress_sender(app: &AppHandle) -> impl FnMut(&str) + '_ {
    let mut last = Instant::now() - Duration::from_secs(1);
    move |msg: &str| {
        if last.elapsed() >= Duration::from_millis(80) {
            last = Instant::now();
            let short: String = msg.chars().take(140).collect();
            let _ = app.emit("progress", short);
        }
    }
}

fn spawn_err(e: tauri::Error) -> String {
    format!("Internal error: {e}")
}

#[tauri::command]
fn last_scan() -> Result<Option<ScanReport>, String> {
    state::load_scan().map_err(|e| format!("Could not read the last scan ({e})."))
}

#[tauri::command]
async fn run_scan(app: AppHandle, quick: bool) -> Result<ScanReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let _busy = BusyGuard::take(&st.busy)?;
        // A new scan makes any earlier check meaningless.
        *st.pending.lock().unwrap() = None;
        let _ = app.emit("progress", "Reading installed apps");
        let env = load_env()?;
        let opts = scan::ScanOptions {
            quick,
            ..Default::default()
        };
        let report = {
            let mut send = progress_sender(&app);
            scan::scan(&env, &opts, &mut send)
        };
        state::save_scan(&report)
            .map_err(|e| format!("The scan finished but could not be saved ({e}), so nothing can be cleaned from it."))?;
        Ok(report)
    })
    .await
    .map_err(spawn_err)?
}

#[derive(Serialize)]
struct PlanItemView {
    number: usize,
    category: &'static str,
    path: PathBuf,
    bytes: u64,
    keep_folder: bool,
    changed_inside: usize,
    /// What inside can't go right now, such as "3 in use by Discord". Empty if nothing.
    blocked: String,
    notes: Vec<String>,
}

#[derive(Serialize)]
struct SkippedView {
    number: usize,
    path: PathBuf,
    reason: String,
}

#[derive(Serialize)]
struct PlanView {
    items: Vec<PlanItemView>,
    skipped: Vec<SkippedView>,
    bytes: u64,
}

fn skipped_view(s: &clean::Skipped) -> SkippedView {
    SkippedView {
        number: s.number,
        path: s.path.clone(),
        reason: s.reason.clone(),
    }
}

/// Checks the picked items again with a fresh scan. Deletes nothing.
#[tauri::command]
async fn prepare_clean(app: AppHandle, numbers: Vec<usize>) -> Result<PlanView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let _busy = BusyGuard::take(&st.busy)?;
        *st.pending.lock().unwrap() = None;
        if numbers.is_empty() {
            return Err("Nothing is selected.".into());
        }
        let saved = state::load_scan()
            .map_err(|e| format!("Could not read the last scan ({e}). Scan again."))?
            .ok_or("No scan yet. Scan first.")?;
        clean::check_scan_age(&saved, scan::now_ms())?;
        let words: Vec<String> = numbers.iter().map(|n| n.to_string()).collect();
        let picks = clean::parse_selection(&words, &saved)?;

        let _ = app.emit("progress", "Checking the items again");
        let env = load_env()?;
        let opts = scan::ScanOptions {
            quick: true,
            ..Default::default()
        };
        let fresh = {
            let mut send = progress_sender(&app);
            scan::scan(&env, &opts, &mut send)
        };
        let plan = clean::prepare(&saved, &picks, &fresh, &env);
        let view = PlanView {
            items: plan
                .items
                .iter()
                .map(|i| PlanItemView {
                    number: i.number,
                    category: i.finding.category.label(),
                    path: i.finding.path.clone(),
                    bytes: i.bytes,
                    keep_folder: i.finding.keep_folder,
                    changed_inside: i.changed_inside,
                    blocked: i.blocked.summary(),
                    notes: i.finding.notes.clone(),
                })
                .collect(),
            skipped: plan.skipped.iter().map(skipped_view).collect(),
            bytes: plan.bytes(),
        };
        *st.pending.lock().unwrap() = Some(Pending {
            plan,
            env,
            made: Instant::now(),
        });
        Ok(view)
    })
    .await
    .map_err(spawn_err)?
}

#[tauri::command]
fn cancel_clean(st: State<'_, AppState>) {
    *st.pending.lock().unwrap() = None;
}

#[derive(Serialize)]
struct ResultView {
    number: usize,
    category: &'static str,
    path: PathBuf,
    before: u64,
    removed: u64,
    /// "done", "partly" or "not"
    status: &'static str,
    /// Why some files were left, such as "3 in use by Discord". Empty if nothing was.
    problems: String,
    declined: bool,
    examples: Vec<String>,
}

#[derive(Serialize)]
struct DriveView {
    drive: PathBuf,
    before: u64,
    after: u64,
}

#[derive(Serialize)]
struct OutcomeView {
    permanent: bool,
    removed: u64,
    all_done: bool,
    results: Vec<ResultView>,
    skipped: Vec<SkippedView>,
    free_space: Vec<DriveView>,
    log_path: PathBuf,
}

/// Deletes what the last check approved, after the user confirmed in the window.
#[tauri::command]
async fn run_clean(app: AppHandle, permanent: bool) -> Result<OutcomeView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let _busy = BusyGuard::take(&st.busy)?;
        // Taken out, so the same check can never be used twice.
        let pending = st
            .pending
            .lock()
            .unwrap()
            .take()
            .ok_or("Nothing is ready to clean. Press Clean again.")?;
        if pending.made.elapsed() > PLAN_MAX_AGE {
            return Err(
                "The check was more than 10 minutes ago. Press Clean again so it runs fresh."
                    .into(),
            );
        }
        let mode = if permanent {
            Mode::Permanent
        } else {
            Mode::Recycle
        };
        let log_path = state::log_file();
        let mut log = std::fs::create_dir_all(state::dir())
            .and_then(|_| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&log_path)
            })
            .map_err(|e| {
                format!(
                    "Could not open the log at {} ({e}). Nothing was deleted.",
                    log_path.display()
                )
            })?;
        let outcome = {
            let mut send = progress_sender(&app);
            clean::execute(&pending.plan, &pending.env, mode, &mut log, &mut send)
        };
        Ok(OutcomeView {
            permanent,
            removed: outcome.removed(),
            all_done: outcome.all_done(),
            results: outcome
                .results
                .iter()
                .map(|r| ResultView {
                    number: r.number,
                    category: r.category.label(),
                    path: r.path.clone(),
                    before: r.before,
                    removed: r.removed,
                    status: if r.done() {
                        "done"
                    } else if r.removed > 0 {
                        "partly"
                    } else {
                        "not"
                    },
                    problems: r.problems.summary(),
                    declined: r.declined,
                    examples: r.problems.examples.clone(),
                })
                .collect(),
            skipped: outcome.skipped.iter().map(skipped_view).collect(),
            free_space: outcome
                .free_space
                .iter()
                .map(|(d, b, a)| DriveView {
                    drive: d.clone(),
                    before: *b,
                    after: *a,
                })
                .collect(),
            log_path,
        })
    })
    .await
    .map_err(spawn_err)?
}

#[derive(Serialize)]
struct LogView {
    text: String,
    path: PathBuf,
}

#[tauri::command]
fn read_log() -> LogView {
    let path = state::log_file();
    LogView {
        text: std::fs::read_to_string(&path).unwrap_or_default(),
        path,
    }
}

/// Opens Explorer with the item selected. Reads nothing and changes nothing.
#[tauri::command]
fn show_in_explorer(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.is_absolute() {
        return Err("Not a full path.".into());
    }
    let target = if p.exists() {
        p
    } else {
        p.parent()
            .filter(|d| d.exists())
            .map(PathBuf::from)
            .ok_or("This item is no longer there.")?
    };
    let mut arg = std::ffi::OsString::from("/select,");
    arg.push(target.as_os_str());
    std::process::Command::new("explorer.exe")
        .arg(arg)
        .spawn()
        .map(drop)
        .map_err(|e| format!("Could not open Explorer ({e})."))
}

fn main() {
    // Keep the deletion log and last scan from before the app was renamed. If the move fails,
    // the old folder is left as it is and a fresh one is used.
    let _ = state::move_old_dir();
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            last_scan,
            run_scan,
            prepare_clean,
            cancel_clean,
            run_clean,
            read_log,
            show_in_explorer,
            update::check_update,
            update::install_update
        ])
        .run(tauri::generate_context!())
        .expect("could not start the PC Clean window");
}
