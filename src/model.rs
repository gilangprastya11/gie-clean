//! The data a scan produces.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// How safe an item is to remove. See the README's "Risk levels".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Can be downloaded or created again.
    Safe,
    /// Probably unneeded, but may hold saves, settings or logins.
    Review,
    /// Shown for information, never offered for deletion.
    InfoOnly,
}

impl Risk {
    pub fn heading(self) -> &'static str {
        match self {
            Risk::Safe => "SAFE - can be downloaded or created again",
            Risk::Review => "REVIEW - probably unneeded, check before deleting",
            Risk::InfoOnly => "INFO ONLY - not worth deleting",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    UsedInstaller,
    SteamLeftover,
    SteamBackup,
    AppLeftover,
    NvidiaInstaller,
    TempFiles,
    CrashDumps,
    Cache,
    LargeFolder,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::UsedInstaller => "Installer",
            Category::SteamLeftover => "Steam leftover",
            Category::SteamBackup => "Steam backup",
            Category::AppLeftover => "App leftover",
            Category::NvidiaInstaller => "NVIDIA installer",
            Category::TempFiles => "Temp files",
            Category::CrashDumps => "Crash dumps",
            Category::Cache => "Cache",
            Category::LargeFolder => "Large folder",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    /// The number the user types to pick this item for deletion.
    /// Only Safe and Review items have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<usize>,
    pub category: Category,
    pub risk: Risk,
    pub path: PathBuf,
    /// Total size of readable files, in bytes.
    pub bytes: u64,
    /// Files or folders that could not be read (often needs administrator access).
    pub unreadable: u64,
    /// Days since anything inside last changed, if known.
    pub last_changed_days: Option<u64>,
    /// Plain-words explanation of why this item is listed.
    pub why: String,
    /// Extra warnings, such as possible save files.
    pub notes: Vec<String>,
    /// Delete only what is inside and keep the folder itself (Temp, crash dump folders).
    #[serde(default)]
    pub keep_folder: bool,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    /// When the scan started, in milliseconds since 1970 (UTC).
    #[serde(default)]
    pub scanned_at_ms: u64,
    /// Items that could be cleaned (Safe and Review) or are worth knowing (InfoOnly).
    pub findings: Vec<Finding>,
    /// The biggest folders, for the user to judge. Never counted as reclaimable.
    pub large_folders: Vec<Finding>,
    /// Problems the scan ran into, such as a missing Steam library.
    pub warnings: Vec<String>,
}

impl ScanReport {
    pub fn total(&self, risk: Risk) -> (u64, usize) {
        self.findings
            .iter()
            .filter(|f| f.risk == risk)
            .fold((0, 0), |(b, n), f| (b + f.bytes, n + 1))
    }
}
