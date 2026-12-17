use gie_clean::clean::{self, Mode};
use gie_clean::{env, report, scan, state};
use std::io::{BufRead, Write};
use std::process::ExitCode;

const HELP: &str = "\
PC Clean - find what is really using space on your PC, and clean it with your approval

USAGE:
    pc-clean scan [--quick] [--json]
    pc-clean clean <ITEMS> [--permanent]
    pc-clean log

SCAN (reads only, never deletes):
    --quick       Skip measuring the biggest folders (much faster)
    --json        Print the results as JSON

CLEAN (deletes items from the last scan, after asking you):
    <ITEMS>       Item numbers from the scan: 1 3 5-7, or \"safe\" for every SAFE item
    --permanent   Delete permanently instead of moving to the Recycle Bin

    Before deleting, PC Clean checks every item again, shows what will go, and waits for
    you to type \"yes\". Items that changed since the scan, or that are in use, are left alone.
    Every action is written to the log.

OTHER:
    log           Show the deletion log
    -h, --help    Show this help
    -V, --version";

fn status_line(msg: &str) {
    // Overwrite one status line instead of flooding the terminal.
    let short: String = msg.chars().take(100).collect();
    let mut err = std::io::stderr();
    let _ = write!(err, "\r\x1b[2K{short}");
    let _ = err.flush();
}

fn load_env() -> Result<env::Env, String> {
    // For end-to-end tests only: run against a fake PC described in a JSON file.
    if let Some(p) = std::env::var_os("GIE_CLEAN_TEST_ENV").filter(|v| !v.is_empty()) {
        eprintln!("Using the test setup in {}", p.to_string_lossy());
        let text = std::fs::read_to_string(&p).map_err(|e| format!("Test setup: {e}"))?;
        return serde_json::from_str(&text).map_err(|e| format!("Test setup: {e}"));
    }
    status_line("Reading installed apps");
    Ok(env::discover())
}

fn run_scan(flags: &[String]) -> ExitCode {
    if let Some(bad) = flags
        .iter()
        .find(|a| !matches!(a.as_str(), "--quick" | "--json"))
    {
        eprintln!("Unknown option \"{bad}\". Run `pc-clean --help`.");
        return ExitCode::from(2);
    }
    let env = match load_env() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let opts = scan::ScanOptions {
        quick: flags.iter().any(|a| a == "--quick"),
        ..Default::default()
    };
    let result = scan::scan(&env, &opts, &mut status_line);
    status_line("");

    let saved = state::save_scan(&result);
    if flags.iter().any(|a| a == "--json") {
        println!("{}", report::to_json(&result));
    } else {
        print!("{}", report::to_text(&result));
    }
    if let Err(e) = saved {
        eprintln!("\nWarning: could not save this scan, so `pc-clean clean` can't use it: {e}");
    }
    ExitCode::SUCCESS
}

fn ask_yes() -> bool {
    print!("\nType yes to continue, or anything else to cancel: ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(n) if n > 0 => line.trim().eq_ignore_ascii_case("yes"),
        _ => false,
    }
}

fn run_clean(args: &[String]) -> ExitCode {
    let mut mode = Mode::Recycle;
    let mut words = Vec::new();
    for a in args {
        match a.as_str() {
            "--permanent" => mode = Mode::Permanent,
            s if s.starts_with("--") => {
                eprintln!("Unknown option \"{s}\". Run `pc-clean --help`.");
                return ExitCode::from(2);
            }
            _ => words.push(a.clone()),
        }
    }
    if words.is_empty() {
        eprintln!(
            "Say which items to delete, for example `pc-clean clean 1 3` or `pc-clean clean safe`."
        );
        return ExitCode::from(2);
    }

    let saved = match state::load_scan() {
        Ok(Some(s)) => s,
        Ok(None) => {
            eprintln!("No scan yet. Run `pc-clean scan` first, then pick items by number.");
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("Could not read the last scan ({e}). Run `pc-clean scan` again.");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = clean::check_scan_age(&saved, scan::now_ms()) {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    let picks = match clean::parse_selection(&words, &saved) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let env = match load_env() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };

    // Check again: a fresh scan must still list each item.
    let opts = scan::ScanOptions {
        quick: true,
        ..Default::default()
    };
    status_line("Checking the items again");
    let fresh = scan::scan(&env, &opts, &mut status_line);
    status_line("");
    let plan = clean::prepare(&saved, &picks, &fresh, &env);
    print!("{}", clean::plan_text(&plan, mode));

    if plan.items.is_empty() {
        println!("\nNothing to delete.");
        return ExitCode::FAILURE;
    }
    if !ask_yes() {
        println!("Cancelled. Nothing was deleted.");
        return ExitCode::SUCCESS;
    }

    let log_path = state::log_file();
    let mut log: Box<dyn Write> = match std::fs::create_dir_all(state::dir()).and_then(|_| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
    }) {
        Ok(f) => Box::new(f),
        Err(e) => {
            eprintln!(
                "Could not open the log at {} ({e}). Nothing was deleted.",
                log_path.display()
            );
            return ExitCode::FAILURE;
        }
    };
    let outcome = clean::execute(&plan, &env, mode, &mut log, &mut status_line);
    status_line("");
    print!("{}", clean::outcome_text(&outcome, &log_path));
    if outcome.all_done() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run_log() -> ExitCode {
    let path = state::log_file();
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            print!("{text}");
            println!("\n(log file: {})", path.display());
        }
        Err(_) => println!(
            "Nothing has been deleted yet. (log file: {})",
            path.display()
        ),
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    match state::move_old_dir() {
        Ok(true) => eprintln!(
            "Moved your deletion log and last scan to {} (the app is now called PC Clean).",
            state::dir().display()
        ),
        Ok(false) => {}
        Err(e) => eprintln!(
            "Note: could not move the old gie-clean folder to {} ({e}). It was left as it is.",
            state::dir().display()
        ),
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    };
    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        "-V" | "--version" => {
            println!("PC Clean (pc-clean) {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "scan" => run_scan(&args[1..]),
        "clean" => run_clean(&args[1..]),
        "log" => run_log(),
        other => {
            eprintln!("Unknown command \"{other}\". Run `pc-clean --help`.");
            ExitCode::from(2)
        }
    }
}
