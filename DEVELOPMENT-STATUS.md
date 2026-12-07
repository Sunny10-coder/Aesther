# AETHER OS development status

Updated: 2026-12-07 19:35 (Asia/Dubai). Version 0.2.0.

## Verification definitions

- **CI verified:** compiled and unit-tested by the Windows Build workflow on a GitHub-hosted `windows-latest` x64 runner.
- **CI behaviour verified:** the workflow installed the MSI, ran the real executable and asserted on its diagnostic output. Stronger than compilation, weaker than desktop observation.
- **Runtime demonstrated:** observed working by a person on an interactive Windows 11 desktop with a GPU and a logged-in session. **Nothing has reached this level.**

A registered widget name is not a completed widget. A shader file is not refraction. A hotkey alone is not a launcher. A green build is not a usable application.

## Latest verified runs

- **Run 33**, commit `6d7ba567b1eb66a3374a3f578448ea50e1daf9a1`, **success**. Added `AETHER-TaskManager.exe`.
  - Measured `AETHER.exe` = **969,728 bytes (0.925 MB)**.
  - Smoke test log asserted: `window created`, `renderer initialized on Hardware adapter`, `indexed 159 applications and 47 user files`, `launcher shortcut registered: Alt+Space`, `first frame rendered`, `exit code 0`, then clean uninstall.
- **Run 34**, commit `8705657dbffb96d562b40abfac4f9fec77549df0`, **success**. `CS_DBLCLKS` so the Task Manager receives double-click messages.
- **Run 35**, commit `8dedf5d07ac00227627ad8a3ce6f37d70cc575eb`, **success**. The MSI now ships all four executables (`AETHER.exe`, `AETHER-Dock.exe`, `AETHER-Notch.exe`, `AETHER-TaskManager.exe`) with a Start Menu folder containing AETHER OS, AETHER Dock, AETHER Notch and AETHER Task Manager shortcuts plus the desktop shortcut. CI asserted every payload file and every shortcut exists after install and is gone after uninstall. Run URL: https://github.com/Sunny10-coder/Aesther/actions/runs/47853795435

## What is CI behaviour verified

- `AETHER.exe` starts visibly by default, supports `--background` and deterministic `--smoke-test`, logs milestones, never starts silently.
- Notification-area icon with Open Launcher, Settings, Open Diagnostic Logs, Exit.
- Global Alt+Space shortcut registration with fallbacks.
- Direct3D 11 + Direct2D + DirectWrite launcher rendering, app/file/calc/command providers, first-frame render asserted in CI.
- Four-executable MSI install and uninstall, including all shortcuts (run 35).

## What compiles but is only CI verified (not behaviour verified)

- `AETHER-TaskManager.exe`: Win32/GDI process monitor with live CPU and RAM history graphs, process table sorted by CPU (PID, name, CPU %, memory), mouse-wheel scrolling, row selection, double-click end-process guarded by a `MessageBoxW` confirmation.
- `AETHER-Dock.exe`: enumerates real top-level windows, draws window icons, magnifies the hovered item, activates/restores on click.
- `AETHER-Notch.exe`: spring-morphing top pill driven by the real media session, battery and clock.

None of these three has a `--smoke-test` mode yet, so CI only proves they build and install.

## Honest limits (not done)

- **Nothing has been observed on an interactive desktop by a person.** The CI runner is headless. This is the most important unverified claim in the project.
- **Live optical refraction is not demonstrated.** The HLSL pass compiles and binds and samples a `BitBlt` backdrop capture; quality has not been seen on a real GPU. Windows.Graphics.Capture with self-exclusion is not implemented.
- Task Manager lacks GPU engine/VRAM, disk and network throughput, process-tree view, signature/owner/path/priority/affinity, and a Direct2D version.
- Dock and Notch use GDI drawing over a DWM backdrop, not the shared Direct2D/HLSL glass renderer. Live thumbnails, pinning, auto-hide, multi-monitor and AppBar reservation are not implemented in the dock. Notifications, timers and file-transfer activities are not wired into the notch.
- Widgets: 3 of 72 have graphical cards (CPU, memory, clock); 7 of 72 have live providers. 65 are not complete.
- File manager: no graphical UI. `aether-files` has tested library operations only.
- Window snapping: zone geometry only; no window is moved.
- Control center, desktop profiles, extension host, automation executor, graphical settings, signed updater, independent crash-recovery process: not implemented.
- Everything integration, clipboard history, Windows Settings search, unit conversion, Flow plugin compatibility: not implemented.

## Executables shipped

| Executable | Purpose | Status |
|---|---|---|
| `AETHER.exe` | Launcher host, glass renderer, tray | CI behaviour verified (run 33/35) |
| `AETHER-Dock.exe` | Floating dock | Built and installed by MSI (run 35); not behaviour verified |
| `AETHER-Notch.exe` | Dynamic Top Notch | Built and installed by MSI (run 35); not behaviour verified |
| `AETHER-TaskManager.exe` | Process/perf monitor | Built and installed by MSI (run 35); not behaviour verified |

## Exact continuation point

1. Add a `--smoke-test` mode to `AETHER-Dock.exe`, `AETHER-Notch.exe` and `AETHER-TaskManager.exe`: create the window, read the real data source once (window list, media/battery, process snapshot), log `window created`, `<source> read: N items`, `exit code 0` to `%APPDATA%\AETHER\logs\<name>.log`, and exit. Extend the CI install test to run each installed executable with `--smoke-test` and assert those lines.
2. Add `AETHER-Files.exe`: graphical file manager over `aether-files` with sidebar (drives, Desktop, Documents, Downloads), breadcrumb, sortable directory table, type-to-filter, Enter to open via ShellExecute, F2 rename, Delete to Recycle Bin via `IFileOperation`/`SHFileOperationW` with confirmation, and Ctrl+C/Ctrl+V copy queue. Add to MSI and CI payload assertions.
3. Launcher integration: `> taskmgr`, `> dock`, `> notch`, `> files` commands launch the companion executables from the install folder.
4. Keep run green after each batch. Never mark a feature complete without a CI behaviour assertion or a stated runtime observation.
