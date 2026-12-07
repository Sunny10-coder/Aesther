# AETHER OS development status

Updated: 2026-12-07 19:30 (Asia/Dubai). Version 0.2.0.

## Verification definitions

- **CI verified:** compiled and unit-tested by the Windows Build workflow on a GitHub-hosted `windows-latest` x64 runner.
- **CI behaviour verified:** the workflow installed the MSI, ran the real executable and asserted on its diagnostic output. Stronger than compilation, weaker than desktop observation.
- **Runtime demonstrated:** observed working by a person on an interactive Windows 11 desktop with a GPU and a logged-in session. **Nothing has reached this level.**

A registered widget name is not a completed widget. A shader file is not refraction. A hotkey alone is not a launcher. A green build is not a usable application.

## Latest verified runs

- **Run 33**, commit `6d7ba567b1eb66a3374a3f578448ea50e1daf9a1`, conclusion **success**. Added `AETHER-TaskManager.exe`. All steps green: tests, release build, size/checksum, WiX 4 MSI, install/startup/uninstall test, artifact upload.
  - Measured `AETHER.exe` = **969,728 bytes (0.925 MB)**.
  - Install/startup smoke test log asserted: `window created`, `renderer initialized on Hardware adapter`, `indexed 159 applications and 47 user files`, `launcher shortcut registered: Alt+Space`, `first frame rendered`, `exit code 0`, then clean uninstall.
  - Artifacts: `AETHER-Portable-x64` (id 16075745410), `AETHER-Installer-x64` (id 16075426268), `AETHER-Diagnostics` (id 16074584757) on run 47852850811.
- **Run 34**, commit `8705657dbffb96d562b40abfac4f9fec77549df0`, conclusion **success**. `CS_DBLCLKS` fix so the Task Manager receives double-click messages.
- **Run 35**, commit `8dedf5d07ac00227627ad8a3ce6f37d70cc575eb`, **in progress at the time of writing**. Ships all four executables in the MSI with Start Menu + companion + desktop shortcuts and extends the install test to assert every payload and shortcut installs and uninstalls. Its result MUST be checked before building on top of it.

## What is CI behaviour verified

- `AETHER.exe` starts visibly by default, supports `--background` and deterministic `--smoke-test`, logs milestones, never starts silently.
- Notification-area icon with Open Launcher, Settings, Open Diagnostic Logs, Exit.
- Global Alt+Space shortcut registration with fallbacks.
- Direct3D 11 + Direct2D + DirectWrite launcher rendering, app/file/calc/command result providers, first-frame render asserted in CI, MSI install/uninstall validated.
- `AETHER-TaskManager.exe` compiles and is built in the workspace: Win32/GDI graphical process monitor with live CPU and RAM history graphs, a process table sorted by CPU (PID, name, CPU %, memory), mouse-wheel scrolling, row selection, and a double-click end-process flow guarded by a `MessageBoxW` confirmation before `TaskManager::end_process`.
- `AETHER-Dock.exe` and `AETHER-Notch.exe` compile (run 32 onward): the dock enumerates real top-level windows, draws icons, magnifies the hovered item and activates on click; the notch morphs with a spring between idle/compact/media/dual/warning/expanded states driven by real media-session, battery and clock data.

## Honest limits (not done)

- **Nothing has been observed on an interactive desktop by a person.** The CI runner is headless (WARP software adapter, no logged-in session). A green smoke test proves the code path reaches Present without error; it does not prove the glass looks correct or that dock/notch/taskmanager interactions feel right. This is the single most important unverified claim in the project.
- **Live optical refraction is not demonstrated.** The HLSL pass compiles and binds and the renderer has a BitBlt backdrop path, but genuine desktop-captured, self-excluded refraction has not been shown on a GPU.
- Task Manager lacks: GPU engine/VRAM, disk and attributable network throughput, process-tree indentation, signature/owner/path/priority/affinity controls, and a Direct2D/DirectWrite version (it is Win32/GDI for now).
- Widgets: 3 of 72 have graphical cards (CPU, memory, clock) inside the launcher; 7 of 72 have live data providers. The other 65 are not complete by the strict definition (graphical layout + live provider).
- File manager: no graphical UI yet. `aether-files` has tested copy/move/rename/delete/enumerate library functions.
- Window snapping: zone geometry implemented and tested; nothing rendered, no window moved.
- Control center, desktop profiles, extension host, automation executor, graphical settings, signed updater, independent crash-recovery process: not implemented.
- Everything integration, clipboard history, Windows Settings search, unit conversion, Flow plugin compatibility: not implemented.

## Executables shipped

| Executable | Purpose | Status |
|---|---|---|
| `AETHER.exe` | Launcher host, glass renderer, tray | CI behaviour verified (run 33) |
| `AETHER-Dock.exe` | Floating dock | CI verified compile; not runtime demonstrated |
| `AETHER-Notch.exe` | Dynamic Top Notch | CI verified compile; not runtime demonstrated |
| `AETHER-TaskManager.exe` | Process/perf monitor | CI verified compile (run 33/34); not runtime demonstrated |

## Exact continuation point

1. **Check run 35** (`8dedf5d0`). If red, the likely cause is a WiX component/GUID or file-source path for one of the three added executables, or the install-test shortcut path strings (`AETHER Dock.lnk`, `AETHER Notch.lnk`, `AETHER Task Manager.lnk`, companion folder `AETHER OS`). Fix and re-run until the four-executable MSI installs and uninstalls cleanly.
2. Add a `--smoke-test` style deterministic self-check to `AETHER-Dock.exe`, `AETHER-Notch.exe` and `AETHER-TaskManager.exe` so CI can assert each initializes, enumerates its real data source and exits 0 without an interactive desktop. This upgrades them from "compiles" to "CI behaviour verified".
3. Next product batch: graphical file manager window (`AETHER-Files.exe`) over the existing `aether-files` operations: sidebar, breadcrumb, directory table, search, and copy/move/delete with confirmation. Then begin converting widget cards from 3/72 toward the full set, each with a live provider, inside the launcher surface.
4. Keep the launcher MSI install/startup/uninstall smoke test green after every batch. Never mark a feature complete without either a CI behaviour assertion or a stated runtime observation.
