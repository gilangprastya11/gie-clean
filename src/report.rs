//! Turns a scan into text for people, or JSON for other programs.

use crate::model::{Finding, Risk, ScanReport};
use std::fmt::Write;

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else if v >= 100.0 {
        format!("{v:.0} {}", UNITS[i])
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

fn age(days: Option<u64>) -> String {
    match days {
        Some(0) => "changed today".into(),
        Some(1) => "changed yesterday".into(),
        Some(d) => format!("changed {d} days ago"),
        None => "empty".into(),
    }
}

fn write_item(out: &mut String, f: &Finding) {
    let num = f.number.map(|n| format!("[{n}]")).unwrap_or_default();
    let _ = writeln!(
        out,
        "{num:>5} {:>9}  {:<16} {}",
        human_size(f.bytes),
        f.category.label(),
        f.path.display()
    );
    let _ = writeln!(
        out,
        "{:>5} {:>9}  {:<16} {} ({})",
        "",
        "",
        "",
        f.why,
        age(f.last_changed_days)
    );
    for note in &f.notes {
        let _ = writeln!(out, "{:>5} {:>9}  {:<16} ! {}", "", "", "", note);
    }
}

pub fn to_text(r: &ScanReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "PC Clean scan - read-only, nothing was changed\n");

    let (safe_b, safe_n) = r.total(Risk::Safe);
    let (rev_b, rev_n) = r.total(Risk::Review);
    let _ = writeln!(out, "Summary");
    let _ = writeln!(
        out,
        "  Safe to remove:     {:>9}  ({safe_n} items)",
        human_size(safe_b)
    );
    let _ = writeln!(
        out,
        "  Check first:        {:>9}  ({rev_n} items)",
        human_size(rev_b)
    );

    for risk in [Risk::Safe, Risk::Review, Risk::InfoOnly] {
        let items: Vec<&Finding> = r.findings.iter().filter(|f| f.risk == risk).collect();
        if items.is_empty() {
            continue;
        }
        let _ = writeln!(out, "\n== {} ==", risk.heading());
        for f in items {
            write_item(&mut out, f);
        }
    }

    if !r.large_folders.is_empty() {
        let _ = writeln!(
            out,
            "\n== BIGGEST FOLDERS - for you to judge, not counted above =="
        );
        for f in &r.large_folders {
            let _ = writeln!(
                out,
                "{:>5} {:>9}  {} ({})",
                "",
                human_size(f.bytes),
                f.path.display(),
                age(f.last_changed_days)
            );
            for note in &f.notes {
                let _ = writeln!(out, "{:>5} {:>9}    {note}", "", "");
            }
        }
    }

    for w in &r.warnings {
        let _ = writeln!(out, "\nWarning: {w}");
    }
    let _ = writeln!(
        out,
        "\nNothing was deleted. To delete items, use their numbers, for example:\n  pc-clean clean 1 3      (or 5-7, or \"safe\" for every SAFE item)\nYou will see the list and be asked before anything is deleted."
    );
    out
}

pub fn to_json(r: &ScanReport) -> String {
    serde_json::to_string_pretty(r).unwrap_or_else(|e| format!("{{\"error\": \"{e}\"}}"))
}
