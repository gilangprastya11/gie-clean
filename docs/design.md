# Design notes

How PC Clean decides what to show, what it may delete, and where it is going next.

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

The space was in forgotten files, so PC Clean looks there first.

## How it works

1. **Scan:** read only, changes nothing.
2. **Explain:** show each item's size, location, what it is, and why it looks unneeded.
3. **Choose:** the user ticks what to remove. Nothing risky is ticked by default.
4. **Check again:** just before deleting, confirm the item has not changed and is not in use.
5. **Delete:** remove only the ticked items.
6. **Report:** show what was deleted, what failed and why, and the space actually freed.

## What it finds

- **Used installers:** setup files in Downloads whose app is already installed.
- **Steam leftovers:** folders in `steamapps\common` that no `appmanifest_*.acf` file refers to, across all Steam libraries.
- **Steam backups:** folders with `.csd`, `.csm` and `sku.sis` files, with whether the game is installed.
- **App leftovers:** AppData folders from apps that are no longer installed.
- **NVIDIA installer files:** contents of NVIDIA App's `ota-artifacts` folder. Never the active driver.
- **Temp files and crash dumps.**
- **Large folders:** the biggest ones, for the user to review. Never marked as safe.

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
- File names and scan results never leave the PC. The only network use is "Check for updates",
  only when pressed: it reads `latest.json` from the newest GitHub release and installs only files
  signed with the project's key.

## How deleting works

1. A scan numbers every SAFE and REVIEW item and saves the result in `%LOCALAPPDATA%\PC Clean\data\last-scan.json`.
   INFO ONLY items and the biggest folders get no number, so they can't be deleted.
2. Cleaning refuses scans older than 24 hours, then scans again and checks each picked item:
   - still listed by the fresh scan (not reinstalled or used since);
   - not changed since the scan (same size, nothing created or modified after it);
   - not protected, not a link, and not a main folder (user profile, AppData, Downloads,
     ProgramData, Temp, Steam libraries, drive roots) or anything that contains one.
3. It shows what will go, with any save warnings, and deletes nothing until you confirm.
4. Right before deleting, every file and folder is opened exclusively. If any is in use or
   needs administrator access, that item is left whole rather than half deleted.
5. Items go to the Recycle Bin unless permanent deletion is chosen. If something is too big for
   the Recycle Bin, Windows asks before deleting it permanently; it never happens silently.
6. Temp and crash dump folders are emptied, not removed. Anything inside them that
   changed after the scan is left alone. Files in use are left out of the size shown before
   confirming, and the programs using them are named. If only those remain, the folder counts
   as cleaned.
7. Links inside a deleted folder are removed as links; what they point to is never touched.
8. Freed space is measured afterwards, not assumed. Every action goes into
   `%LOCALAPPDATA%\PC Clean\data\deletions.log`.

## Rules learned from the first real scan

- AppData folders changed in the last 7 days count as in use, not leftovers.
- AppData folders with saves changed in the last 30 days are skipped. Steam doesn't record
  a game's publisher, so a folder like `Pearl Abyss` (Crimson Desert saves) can't be matched
  to its game by name.
- A folder whose name says "Saves" is treated as holding saves.
- Folders that can't be read show as warnings, not as "0 B" items.

## Not included

- Registry cleaning
- "RAM booster" features
- Automatic deletion of caches that Windows or games will just rebuild
- Ads, bundled software or tracking

## Roadmap

1. Read-only scanner that prints a report (done in 0.1)
2. Tests using fake folders, never real user files (done)
3. Deletion with approval, re-checking and a log (done in 0.2)
4. Desktop window and installer (done in 0.3)
5. Later:
   - **Startup review:** list startup apps, logon tasks and services, and turn chosen ones off in a way that can be undone.
   - **Memory view:** show which programs use the most RAM.
   - **"What installed this?":** trace a program to its source using folder dates and files.
   - **Reminders:** an optional monthly scan that never deletes by itself.

Still open: Indonesian as well as English, and whether to ask for administrator access when an
item needs it or leave such items out.
