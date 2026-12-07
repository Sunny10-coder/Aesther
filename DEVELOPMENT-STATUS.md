# AETHER OS development status

Updated: 2026-12-07 10:16 (Asia/Dubai). Version 0.2.0.

## Verification definitions

- **CI verified:** compiled and unit-tested by the Windows Build workflow on a GitHub-hosted `windows-latest` x64 runner.
- **CI behaviour verified:** the workflow installed the MSI, ran the real executable and asserted on its diagnostic output. Stronger than compilation, weaker than desktop observation.
- **Runtime demonstrated:** observed working by a person on an interactive Windows 11 desktop with a GPU and a logged-in session. **Nothing has reached this level.**

A registered widget name is not a completed widget. A shader file is not refraction. A hotkey alone is not a launcher. A green build is not a usable application.

## Latest verified baseline

The latest observed successful run before this commit is **run 32**, commit `08825ebe6c1019e13d0f3c2c34fb48dd2d44d91d`, conclusion success. It compiled the workspace on `windows-latest`, ran tests, built the x64 release executable, built the WiX 4 MSI, ran install/startup/uninstall verification and uploaded artifacts.

Previously verified behaviour includes:

- `AETHER.exe` starts visibly by default, supports `--background` and deterministic `--smoke-test`, logs startup milestones, and avoids silent startup failure.
- Windows notification area icon with Open Launcher, Settings, Open Diagnostic Logs and Exit.
- Global launcher shortcut registration with fallbacks.
- Direct3D 11/Direct2D/DirectWrite launcher rendering, app/file/calc/command results, first-frame render smoke test and MSI install/uninstall validation.
- Floating dock process and Dynamic Top Notch process now compile after the `InvalidateRect` import fix, but have not been runtime-observed on a desktop.

## This commit: graphical Task Manager batch

Added `AETHER-TaskManager.exe` as a real native Win32 graphical process monitor in `crates/aether-taskmanager/src/main.rs`.

Implemented in this batch:

- Separate native process so Task Manager UI failure cannot take down the launcher.
- Win32/GDI graphical interface with a DWM backdrop.
- Live CPU and RAM graphs refreshed once per second.
- Process table sorted by CPU usage with PID, name, CPU percentage and memory usage.
- Mouse wheel scrolling.
- Row selection.
- Double-click safe end-process flow with `MessageBoxW` confirmation before calling `TaskManager::end_process`.
- Cargo binary target `AETHER-TaskManager` added to `crates/aether-taskmanager/Cargo.toml`, so the Windows workflow builds it with the rest of the workspace.

Not yet done in this Task Manager batch:

- GPU engine usage, VRAM, disk throughput and attributable network throughput.
- Process tree indentation and parent/child grouping in the graphical table.
- Digital signature status, executable path, owner, uptime, priority and CPU affinity controls.
- Direct2D/DirectWrite version of the UI; this batch intentionally uses Win32/GDI to get a functional graphical management surface into CI quickly.
- Installer shortcut for `AETHER-TaskManager.exe` and launcher integration command.

## Verification state

| Item | Status |
|---|---|
| Workspace compiles, unit tests pass | CI verified through run 32 (`08825ebe`) |
| MSI installs, payload and shortcuts present | CI behaviour verified through run 32 |
| Executable starts, creates window, initializes renderer, renders a frame | CI behaviour verified through run 32 |
| MSI uninstalls cleanly | CI behaviour verified through run 32 |
| Graphical launcher on real desktop | Not runtime demonstrated |
| Floating dock on real desktop | Not runtime demonstrated |
| Dynamic Top Notch on real desktop | Not runtime demonstrated |
| Graphical Task Manager | Implemented in this commit, pending CI |
| Anything observed on a real desktop by a person | **Not done** |

The CI runner is headless. It has no interactive desktop session, so a passing smoke test proves the code path reaches Present without error on WARP. It does **not** prove the glass looks correct, that shell windows appear where expected, or that tray/dock/notch/taskmanager interactions feel correct.

## Current implementation count, strict

- Launcher: graphical interface exists with search input, keyboard navigation, app/file/calc/command providers and application launching. Runtime desktop observation still pending.
- Glass: shader compiles and binds and the renderer captures via BitBlt fallback path; live optical quality is unverified and not called complete.
- Widgets: 3 of 72 have graphical cards (CPU, memory, clock) in the launcher. 7 of 72 have live data providers. The other 65 are not complete.
- Dock: rendered Win32 process with real top-level window enumeration, icons, hover magnification and activation. Not runtime demonstrated.
- Notch: rendered Win32 process with media, battery and clock activity states. Not runtime demonstrated.
- File manager: no graphical UI. Filesystem operations exist as library functions with tests.
- Task Manager: graphical process/RAM/CPU UI implemented in this commit, pending CI and desktop observation.
- Window snapping: zone geometry is implemented and tested, but nothing is rendered and no window is ever moved.
- Control center, desktop profiles, extension host, automation executor, graphical settings, signed updater, independent crash-recovery process: none implemented.
- Everything integration, clipboard history, Windows Settings search, unit conversion, Flow plugin compatibility: not implemented.

## Exact continuation point

1. Wait for the Windows Build run triggered by this commit. If red, likely compile failure areas are: `sysinfo::refresh_processes` arity, `MessageBoxW` return comparison, `WM_MOUSEWHEEL` high-word extraction, or `windows` 0.58 handle constructors in `AETHER-TaskManager.exe`.
2. If green, add `AETHER-TaskManager.exe`, `AETHER-Dock.exe` and `AETHER-Notch.exe` as installed payloads and Start Menu shortcuts in `packaging/wix/aether.wxs`, then extend CI to assert those files install and uninstall.
3. Next product batch: graphical file manager window using the existing `aether-files` operations, with sidebar, breadcrumb, directory table, search and safe copy/move/delete confirmation. Keep the launcher and MSI smoke test green after each batch.
