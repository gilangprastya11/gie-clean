# Changelog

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
