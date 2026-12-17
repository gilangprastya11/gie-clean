# PC Clean (gie-clean)

By glg-nanikore. A Windows cleanup app that finds what is really using space, explains it in plain words, and deletes only what the user approves.

**Status:** version 0.3. Scans, and deletes the items you pick after asking you, from a
desktop window or the command line.

## Desktop window

```
cargo build --release -p gie-clean-app
.\target\release\PCClean.exe
```

### Installer

```
cd app
npx @tauri-apps/cli@2.13.1 build
```

This makes `target\release\bundle\nsis\PC Clean_0.3.0_x64-setup.exe` (about 2 MB). It installs for
the current user only (no administrator prompt) into `%LOCALAPPDATA%\PC Clean`, adds Start menu and
desktop shortcuts and an entry in Settings > Apps, and uninstalls cleanly. The scan and log live in
`%LOCALAPPDATA%\PC Clean\data`, which uninstalling leaves alone. The installer is not code-signed,
so Windows SmartScreen shows "Windows protected your PC" the first time: choose More info, then Run
anyway. The command-line `pc-clean.exe` is not part of the installer.

The first build downloads the NSIS tools from GitHub; if the connection drops, run it again.

The window, **PC Clean**, lives in `app/` (Tauri 2, plain HTML/CSS/JS in `app/ui/`, no web fonts or downloads,
so it works offline). It calls the same library as the command line, so every check below still
applies. In the window:

- **Full scan / Quick scan** read only. SAFE items are ticked for you; REVIEW items never are.
- **Clean selected** first checks the picked items again, then shows what will go and what was
  left alone, and waits for you to confirm. The check expires after 10 minutes.
- **Delete permanently** is off by default, needs an extra "I understand" tick, and switches
  back off after every clean.
- **Biggest folders** and **Deletion log** are read-only views. The folder buttons open Explorer.

To try the window on a fake PC instead of real files, set `GIE_CLEAN_TEST_ENV` and
`GIE_CLEAN_HOME` as for the command line tests before starting it.

## Using the command line

```
cargo build --release
.\target\release\pc-clean.exe scan               # full scan, including the biggest folders
.\target\release\pc-clean.exe scan --quick       # skip the biggest folders
.\target\release\pc-clean.exe scan --json        # results as JSON
.\target\release\pc-clean.exe clean 1 3 5-7      # delete items by their number in the last scan
.\target\release\pc-clean.exe clean safe         # every SAFE item
.\target\release\pc-clean.exe clean 4 --permanent  # skip the Recycle Bin
.\target\release\pc-clean.exe log                # what has been deleted
cargo test                                        # tests use fake folders, never real files
```

The project and library are named gie-clean; the programs are named PC Clean. Data from before 0.3
(`%LOCALAPPDATA%\gie-clean`, or files directly in `%LOCALAPPDATA%\PC Clean`) is moved to
`%LOCALAPPDATA%\PC Clean\data` the first time either program runs.

Written in Rust. Needs Rust (rustup.rs) and the Visual Studio C++ Build Tools to build.
The built `pc-clean.exe` (command line) and `PCClean.exe` (window) run on their own.

### How deleting works

1. `scan` numbers every SAFE and REVIEW item and saves the result in `%LOCALAPPDATA%\PC Clean\data\last-scan.json`.
   INFO ONLY items and the biggest folders get no number, so they can't be deleted.
2. `clean` refuses scans older than 24 hours, then scans again and checks each picked item:
   - still listed by the fresh scan (not reinstalled or used since);
   - not changed since the scan (same size, nothing created or modified after it);
   - not protected, not a link, and not a main folder (user profile, AppData, Downloads,
     ProgramData, Temp, Steam libraries, drive roots) or anything that contains one.
3. It shows what will go, with any save warnings, and deletes nothing unless you type `yes`.
4. Right before deleting, every file and folder is opened exclusively. If any is in use or
   needs administrator access, that item is left whole rather than half deleted.
5. Items go to the Recycle Bin unless `--permanent` is given. If something is too big for the
   Recycle Bin, Windows asks before deleting it permanently; it never happens silently.
6. Temp and crash dump folders are emptied, not removed. Anything inside them that
   changed after the scan is left alone.
7. Links inside a deleted folder are removed as links; what they point to is never touched.
8. Freed space is measured afterwards, not assumed. Every action goes into
   `%LOCALAPPDATA%\PC Clean\data\deletions.log`.

### Testing

`cargo test` builds fake PCs in temporary folders (31 tests; GUI test helpers are in `tools\gui-test\`). They cover numbering and picking,
old scans, changed and reinstalled items, protected and linked folders, files in use, read-only
files, junction targets, emptying Temp, the Recycle Bin (tests remove their own items from it
afterwards), and the real `pc-clean.exe` end to end, with `GIE_CLEAN_TEST_ENV` (a fake PC as
JSON) and `GIE_CLEAN_HOME` (where the scan and log go).

Docker can't be used for testing here: Windows 11 Home only runs Linux containers, and
gie-clean depends on Windows itself (Recycle Bin, registry).

### Rules learned from the first real scan

- AppData folders changed in the last 7 days count as in use, not leftovers.
- AppData folders with saves changed in the last 30 days are skipped. Steam doesn't record
  a game's publisher, so a folder like `Pearl Abyss` (Crimson Desert saves) can't be matched
  to its game by name.
- A folder whose name says "Saves" is treated as holding saves.
- Folders that can't be read show as warnings, not as "0 B" items.

## Why

Most cleaners focus on caches and the registry. In the manual cleanup this idea comes from, those barely mattered:

| What we found | Size |
|---|---|
| Forgotten Steam backup of a game that was already installed | 108 GB |
| NVIDIA driver installer and unpacked files, already installed | 3.9 GB |
| Folders left behind by uninstalled Steam games | 1.5 GB |
| Used installers in Downloads | 1 GB |
| AppData leftovers from removed games | about 0.75 GB |
| Thumbnail cache | 7 MB |

The space was in forgotten files, so gie-clean should look there first.

## How it works

1. **Scan:** read only, changes nothing.
2. **Explain:** show each item's size, location, what it is, and why it looks unneeded.
3. **Choose:** the user ticks what to remove. Nothing risky is ticked by default.
4. **Check again:** just before deleting, confirm the item has not changed and is not in use.
5. **Delete:** remove only the ticked items.
6. **Report:** show what was deleted, what failed and why, and the space actually freed.

## Features

### First version

- **Used installers:** setup files in Downloads whose app is already installed.
- **Steam leftovers:** folders in `steamapps\common` that no `appmanifest_*.acf` file refers to, across all Steam libraries.
- **Steam backups:** folders with `.csd`, `.csm` and `sku.sis` files. Show whether the game is installed.
- **App leftovers:** AppData folders from apps that are no longer installed.
- **NVIDIA installer files:** contents of NVIDIA App's `ota-artifacts` folder. Never the active driver.
- **Temp files and crash dumps.**
- **Large folders:** list the biggest ones for the user to review. Never mark them as safe automatically.

### Later

- **Startup review:** list startup apps, logon tasks and services, and turn chosen ones off in a way that can be undone.
- **Memory view:** show which programs use the most RAM.
- **"What installed this?":** trace a program to its source using folder dates and files, as we did with AntiCheatExpert.
- **Reminders:** an optional monthly scan that never deletes by itself.

## Risk levels

| Level | Meaning | Examples |
|---|---|---|
| Safe | Can be downloaded or created again | Used installers, temp files |
| Review | Probably unneeded, but may hold saves, settings or logins | AppData leftovers, old game folders, backups |
| Info only | Shown, but not offered for deletion | Graphics caches, thumbnail cache, personal folders |
| Protected | Never touched | Windows files, active drivers, installed apps |

## Safety rules

- Never delete anything without the user's approval.
- Look for saves, screenshots and settings before offering a game folder.
- "Not in the installed apps list" is not proof that something is unused. Portable games do not appear there.
- Do not follow links or junctions. For example, `C:\Users\All Users` points to `C:\ProgramData`, so the same file can be found twice.
- Skip files that are in use.
- If access is denied, report it. Do not force it or change permissions.
- Use the Recycle Bin where possible, and say clearly when a deletion is permanent.
- Keep a local log of every deletion.
- Work offline. File names and scan results never leave the PC.

## Not included

- Registry cleaning
- "RAM booster" features
- Automatic deletion of caches that Windows or games will just rebuild
- Ads, bundled software or tracking

## To decide before building

- ~~**App type:**~~ decided: both; command line first, then a desktop window.
- ~~**Technology:**~~ decided: Rust, with Tauri 2 for the window.
- **Audience:** personal use only, or shared with others? Sharing adds code signing, an installer and more testing.
- **Language:** English, Indonesian or both?
- ~~**Recycle Bin limits:**~~ decided: Windows asks before deleting anything too big for it; `--permanent` skips the bin.
- **Administrator access:** ask only when needed, or leave those items out?

## Suggested build order

1. Read-only scanner that prints a report (done in 0.1)
2. Tests using fake folders, never real user files (done: 31 tests)
3. Deletion with approval, re-checking and a log (done in 0.2)
4. Desktop interface (done in 0.3)
5. Startup and memory tools

## First version is done when

- A scan changes nothing on the PC.
- It finds each first-version category in the test folders.
- It never offers a protected item for deletion.
- Only ticked items are deleted, and every failure is reported.
- The freed space it reports matches the real change on the drive.
