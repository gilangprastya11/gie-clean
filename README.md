<p align="center"><img src="app/icons/icon.png" width="96" alt="PC Clean icon"></p>

<h1 align="center">PC Clean</h1>

<p align="center">
Finds what is really using space on your Windows PC, explains it in plain words,<br>
and cleans only what you approve.
</p>

<p align="center">
<a href="https://github.com/gilangprastya11/gie-clean/actions/workflows/ci.yml"><img src="https://github.com/gilangprastya11/gie-clean/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT license"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0E7490.svg" alt="Windows 10 and 11">
</p>

<p align="center"><img src="docs/screenshots/scan-results-dark.png" width="820" alt="PC Clean showing scan results: safe items ticked, items to check first, and a Clean selected button"></p>

Most cleaners chase caches and the registry. The space on a real PC is usually somewhere else:
a forgotten 108 GB Steam backup, a 4 GB NVIDIA installer that was already installed, folders left
behind by uninstalled games. PC Clean looks there first.

## What it finds

| | |
|---|---|
| **Used installers** | Setup files in Downloads for apps that are already installed |
| **Steam leftovers and backups** | Game folders no Steam library refers to, and old backups |
| **App leftovers** | AppData folders from apps that are gone (skipped if they hold recent saves) |
| **NVIDIA installer files** | Unpacked driver installers, never the active driver |
| **Temp files and crash dumps** | Emptied, never removed; files in use are skipped |
| **Biggest folders** | Listed for you to look at, never offered for deletion |

## Safe by design

- **Scanning changes nothing.** Only items marked *Safe* are ticked for you; *Check first* items never are.
- **Checks again before deleting.** Anything changed, reinstalled or in use since the scan is left alone.
- **Recycle Bin by default.** Permanent deletion needs an extra tick and switches itself off afterwards.
- **Never touches** Windows files, active drivers, installed apps, links, or main folders like your profile or Downloads.
- **Keeps a log** of every deletion, and reports the space actually freed.
- **Works offline.** No accounts, ads, tracking or downloads. Nothing leaves your PC.

<p align="center"><img src="docs/screenshots/confirm.png" width="640" alt="Confirm dialog listing the six items that will move to the Recycle Bin"></p>

## Install

Download `PC Clean_x.y.z_x64-setup.exe` from [Releases](https://github.com/gilangprastya11/gie-clean/releases) and run it.

- Installs for your user only, so no administrator prompt, into `%LOCALAPPDATA%\PC Clean`.
- Adds Start menu and desktop shortcuts, and uninstalls from Settings > Apps.
- The installer is not code-signed yet, so Windows SmartScreen asks first: choose **More info**, then **Run anyway**.
- Your scan and deletion log live in `%LOCALAPPDATA%\PC Clean\data`; uninstalling leaves them.

To clean items that need administrator access (some crash dump folders), right-click PC Clean and choose **Run as administrator**.

## Command line

`pc-clean.exe` does everything the window does:

```
pc-clean scan                 # full scan, including the biggest folders
pc-clean scan --quick         # skip the biggest folders
pc-clean scan --json          # results as JSON
pc-clean clean 1 3 5-7        # clean items by their number in the last scan
pc-clean clean safe           # every Safe item
pc-clean clean 4 --permanent  # skip the Recycle Bin
pc-clean log                  # what has been deleted
```

`clean` refuses scans older than 24 hours and waits for you to type `yes`.

## Build from source

Needs [Rust](https://rustup.rs), the Visual Studio C++ Build Tools, and Node.js for the installer.

```
cargo build --release                  # target\release\pc-clean.exe and PCClean.exe
cargo test --workspace                 # fake PCs in temporary folders, never your real files
cd app && npx @tauri-apps/cli@2.13.1 build   # target\release\bundle\nsis\PC Clean_*_x64-setup.exe
```

Pushing a tag like `v0.3.0` builds the installer on GitHub and attaches it to a draft release.

| Folder | What is in it |
|---|---|
| `src/` | The `gie-clean` library (scanning, detection, cleaning) and the `pc-clean` command line |
| `app/` | The desktop window: Tauri 2 with plain HTML, CSS and JS in `app/ui/`, no web fonts |
| `tests/` | Tests that build fake PCs, including Recycle Bin and files-in-use cases |
| `tools/gui-test/` | Scripts to run the window against a fake PC and take screenshots |
| `docs/` | [Design notes](docs/design.md): risk levels, safety rules, how deleting works, roadmap |

To try the window on a fake PC, set `GIE_CLEAN_TEST_ENV` (a fake PC as JSON) and
`GIE_CLEAN_HOME` (where its scan and log go), or use `tools/gui-test/launch.ps1`.

## License

[MIT](LICENSE). Made by **glg-nanikore**.
