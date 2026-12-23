# Changelog

## 0.4.0

- New look: bright tiles, sticker drawings and a raccoon that shows what PC Clean is doing.
  Ticked items fly into your bag. Respects the Windows setting that turns animations off.
- New logo.
- The totals at the top no longer count items you already cleaned.
- Clearer messages when checking for updates.

## 0.3.1

- **Check for updates** button: downloads and installs new versions. PC Clean goes
  online only when you press it, and refuses updates not signed by its maker.
- Temp and crash dump folders count as cleaned when only files that programs are using remain,
  instead of "Partly cleaned".
- Shows which programs are using the skipped files, so you know what to close.
- Full scans are faster: each folder is measured once instead of twice, several at a time.
- The size shown before confirming leaves out files that are in use.
- Fixed: a DLL loaded by a running program was not seen as in use, so it showed up as
  "other problem", and a permanent delete could leave its folder half deleted.

## 0.3.0

- Desktop window, **PC Clean** (Tauri 2): quick and full scans, ticking, a confirm dialog that
  re-checks items first, a "Delete permanently" switch that needs an extra tick and turns itself
  off after each clean, Biggest folders and Deletion log views, light and dark themes. Works offline.
- Per-user Windows installer (no administrator prompt) with Start menu and desktop shortcuts.
- Programs renamed: `PCClean.exe` (window) and `pc-clean.exe` (command line).
- Data moved to `%LOCALAPPDATA%\PC Clean\data`; older data is moved there automatically.

## 0.2.0

- `clean`: deletes picked items after a fresh re-check and a typed `yes`, to the Recycle Bin by
  default or permanently with `--permanent`. Files in use leave their item whole.
- Every action is written to a deletion log; `log` shows it.

## 0.1.0

- Read-only scanner: used installers, Steam leftovers and backups, AppData leftovers, NVIDIA
  installer files, temp files, crash dumps and the biggest folders.
