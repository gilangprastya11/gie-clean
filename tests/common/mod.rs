//! A fake PC built in a temporary folder, shared by the test files.
//! Tests never touch real user files.
#![allow(dead_code)]

use gie_clean::env::{Env, InstalledApp};
use gie_clean::model::{Finding, ScanReport};
use gie_clean::scan::{scan, ScanOptions};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tempfile::TempDir;

/// Every test folder starts with this, so tests can find their own items in the Recycle Bin.
pub const TEST_PREFIX: &str = "gie-clean-test-";

pub fn file(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

pub fn text(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// A directory junction, like `C:\Users\All Users`. Creating one needs no admin rights.
pub fn junction(link: &Path, target: &Path) {
    let ok = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("run mklink")
        .status
        .success();
    assert!(ok, "could not create junction {}", link.display());
}

pub fn app(name: &str) -> InstalledApp {
    InstalledApp {
        name: name.into(),
        ..Default::default()
    }
}

pub struct FakePc {
    pub _dir: TempDir,
    pub root: PathBuf,
    pub env: Env,
}

pub fn fake_pc() -> FakePc {
    let dir = tempfile::Builder::new()
        .prefix(TEST_PREFIX)
        .tempdir()
        .unwrap();
    // Use the full path: the temp folder can be an 8.3 short name (C:\Users\RUNNER~1\...),
    // but the Recycle Bin records the full one, so tests comparing them would fail.
    let root = long_path(dir.path());
    let c = root.join("C");
    let d = root.join("D");
    let profile = c.join(r"Users\tester");
    let local = profile.join(r"AppData\Local");
    let program_data = c.join("ProgramData");
    let windir = c.join("Windows");

    // Downloads: one installer for an installed app, one for an unknown app.
    file(
        &profile.join(r"Downloads\Programs\SilverPalace_1.2.8_2345.exe"),
        3000,
    );
    file(
        &profile.join(r"Downloads\Programs\setup_mystery_game_1.0.exe"),
        2000,
    );
    file(&profile.join(r"Downloads\notes.txt"), 10);

    // Steam: main folder plus a second library on D, listed with escaped backslashes.
    let steam = c.join("Steam");
    let lib2 = d.join("SteamLibrary");
    text(
        &steam.join(r"steamapps\libraryfolders.vdf"),
        &format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            steam.display().to_string().replace('\\', "\\\\"),
            lib2.display().to_string().replace('\\', "\\\\"),
        ),
    );
    text(
        &lib2.join(r"steamapps\appmanifest_3321460.acf"),
        "\"AppState\"\n{\n\t\"appid\"\t\t\"3321460\"\n\t\"name\"\t\t\"Crimson Desert Enhanced\"\n\t\"installdir\"\t\t\"Crimson Desert\"\n}\n",
    );
    file(
        &lib2.join(r"steamapps\common\Crimson Desert\bin64\CrimsonDesert.exe"),
        5000,
    );
    file(&lib2.join(r"steamapps\common\Old Game\data.pak"), 4000);
    file(
        &lib2.join(r"steamapps\common\Old Game\Saved\SaveGames\slot1.sav"),
        100,
    );
    fs::create_dir_all(lib2.join(r"steamapps\common\Empty Game")).unwrap();

    // A Steam backup of the installed game, at the top of drive D.
    let backup = d.join("Crimson Desert Enhanced");
    file(&backup.join("3321461_depotcache_1.csd"), 6000);
    file(&backup.join("3321461_depotcache_1.csm"), 50);
    text(
        &backup.join("sku.sis"),
        "\"SKU\"\n{\n\t\"name\"\t\t\"Crimson Desert Enhanced\"\n\t\"apps\"\n\t{\n\t\t\"0\"\t\t\"3321460\"\n\t}\n}\n",
    );

    // NVIDIA installer files.
    file(
        &program_data.join(
            r"NVIDIA Corporation\NVIDIA App\UpdateFramework\ota-artifacts\grd\621.47-notebook.exe",
        ),
        7000,
    );

    // Temp files and crash dumps.
    file(&local.join(r"Temp\tmp1.tmp"), 300);
    file(
        &program_data.join(r"AntiCheatExpert\CrashDumps\1\dump.df.z"),
        200,
    );

    // AppData: a leftover with a junction to a big folder, plus folders owned by installed apps.
    let leftover = local.join("YostarJP");
    file(&leftover.join("settings.dat"), 1500);
    let big = root.join("big-target");
    file(&big.join("huge.bin"), 50_000);
    junction(&leftover.join("link-to-big"), &big);
    file(&local.join(r"Discord\app.dat"), 1500);
    file(&local.join(r"Pearl Abyss\CD\save\123\slot0"), 1500);
    // Saves of a game whose publisher we can't see (like a Steam game).
    file(&local.join(r"Unknown Studio\CD\save\123\slot0"), 1500);
    // Only the folder's name says it holds saves (like a GTA V emulator save folder).
    file(
        &profile.join(r"AppData\Roaming\Goldberg SocialClub Emu Saves\12345\data.bin"),
        1500,
    );
    file(
        &profile.join(r"AppData\LocalLow\PananaStudio\StarSailors\save\slot.dat"),
        1500,
    );
    file(
        &local.join(r"Microsoft\Windows\Explorer\thumbcache_32.db"),
        400,
    );

    // Protected: Windows files must never be reported, but Windows\Temp may be.
    file(&windir.join(r"System32\big.dll"), 9000);
    file(&windir.join(r"Temp\old.log"), 100);

    // A fake "All Users"-style junction at the top of drive C, back into ProgramData.
    fs::create_dir_all(&c).unwrap();
    junction(&c.join("All Users"), &program_data);

    let env = Env {
        downloads: profile.join("Downloads"),
        roaming_appdata: profile.join(r"AppData\Roaming"),
        local_low: profile.join(r"AppData\LocalLow"),
        temp: local.join("Temp"),
        protected: vec![windir.clone()],
        steam_path: Some(steam),
        fixed_drives: vec![c.clone(), d.clone()],
        installed_apps: vec![
            app("Silver Palace"),
            app("Discord"),
            InstalledApp {
                name: "Crimson Desert Enhanced".into(),
                publisher: "Pearl Abyss".into(),
                ..Default::default()
            },
        ],
        local_appdata: local,
        program_data,
        user_profile: profile,
        windir,
    };
    FakePc {
        _dir: dir,
        root,
        env,
    }
}

pub fn opts() -> ScanOptions {
    ScanOptions {
        quick: false,
        min_leftover_bytes: 1000,
        min_large_bytes: 1,
        large_limit: 50,
        // Every fake file was just created, so don't treat "recent" as "in use" by default.
        leftover_quiet_days: 0,
        leftover_saves_quiet_days: 0,
    }
}

pub fn run(pc: &FakePc) -> ScanReport {
    scan(&pc.env, &opts(), &mut |_| {})
}

pub fn by_name<'a>(r: &'a ScanReport, name: &str) -> Option<&'a Finding> {
    r.findings
        .iter()
        .find(|f| f.path.file_name().is_some_and(|n| n == name))
}

/// Every file and folder with its size and modified time.
pub fn snapshot(root: &Path) -> BTreeMap<PathBuf, (u64, Option<SystemTime>)> {
    let mut map = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir).unwrap().flatten() {
            let m = fs::symlink_metadata(e.path()).unwrap();
            map.insert(e.path(), (m.len(), m.modified().ok()));
            if m.is_dir() && !m.file_type().is_symlink() {
                stack.push(e.path());
            }
        }
    }
    map
}

/// Waits a little over a second, so files made by `fake_pc` count as older than the next
/// scan (deleting allows a second of clock margin).
pub fn settle() {
    std::thread::sleep(std::time::Duration::from_millis(1100));
}

/// Items in the Recycle Bin whose original path is under `root`: (info file, original path).
/// Reads the `$I` files in `<drive>\$Recycle.Bin\<user SID>`.
pub fn recycled_under(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let drive = root.components().next().unwrap().as_os_str().to_owned();
    let bin = PathBuf::from(format!("{}\\$Recycle.Bin", drive.to_string_lossy()));
    let want = root.to_string_lossy().to_lowercase();
    let mut out = Vec::new();
    let Ok(users) = fs::read_dir(&bin) else {
        return out;
    };
    for user in users.flatten() {
        let Ok(items) = fs::read_dir(user.path()) else {
            continue; // Other users' folders are not readable.
        };
        for item in items.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if !name.starts_with("$I") {
                continue;
            }
            let Ok(data) = fs::read(item.path()) else {
                continue;
            };
            // Version 2: header(8) size(8) time(8) length(4) then UTF-16 path.
            // Version 1: header(8) size(8) time(8) then a fixed 260-char path.
            let start = if data.first() == Some(&2) { 28 } else { 24 };
            if data.len() <= start {
                continue;
            }
            let units: Vec<u16> = data[start..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|&u| u != 0)
                .collect();
            let original = PathBuf::from(String::from_utf16_lossy(&units));
            if original.to_string_lossy().to_lowercase().starts_with(&want) {
                out.push((item.path(), original));
            }
        }
    }
    out
}

/// Removes this test's own items from the Recycle Bin, so tests leave nothing behind.
pub fn purge_recycled(root: &Path) {
    for (info, _) in recycled_under(root) {
        let name = info
            .file_name()
            .unwrap()
            .to_string_lossy()
            .replacen("$I", "$R", 1);
        let data = info.with_file_name(name);
        if let Ok(m) = fs::symlink_metadata(&data) {
            if m.is_dir() {
                let _ = fs::remove_dir_all(&data);
            } else {
                let _ = fs::remove_file(&data);
            }
        }
        let _ = fs::remove_file(&info);
    }
}

/// The full form of an existing path, without the `\\?\` prefix `canonicalize` adds.
fn long_path(p: &Path) -> PathBuf {
    let full = std::fs::canonicalize(p).unwrap();
    let s = full.to_string_lossy();
    PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}
