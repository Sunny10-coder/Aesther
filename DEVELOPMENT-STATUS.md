# AETHER OS development status

Updated: 2026-12-06

This file uses strict definitions:

- **Implemented, awaiting CI**: concrete code exists but the current commit has not passed Windows CI yet.
- **Demonstrated**: Windows CI compiled/tests passed, and where relevant runtime behaviour was exercised.
- **In progress**: partial implementation exists but the specification is not satisfied.
- **Not implemented**: no production implementation exists.

No registered widget name is counted as a completed widget. No shader is counted as demonstrated optical refraction until compilation, pipeline binding, drawing and live desktop backdrop capture are validated.

## Current commit scope

| Area | Status | Exact evidence / remaining work |
|---|---|---|
| 20-crate Cargo workspace | Implemented, awaiting CI | All named crates contain manifests and source. Windows workflow compiles the workspace. |
| D3D11 device and context | Implemented, awaiting CI | `aether-renderer` creates a hardware D3D11 BGRA device. |
| DirectComposition surface | Implemented, awaiting CI | Composition swapchain is attached to a DirectComposition visual and HWND target. |
| Glass HLSL compile and binding | Implemented, awaiting CI | Runtime `D3DCompile`; VS/PS created and bound; constants, SRV and sampler bound; fullscreen strip drawn and presented. |
| Genuine live desktop backdrop sampling | In progress | Optical shader runs over a GPU texture, but the SRV currently contains a neutral generated backdrop. Windows Graphics Capture must replace this with the live desktop/window backdrop. Therefore genuine live optical refraction is not classified complete. |
| Alt+Space | Implemented, awaiting CI | `RegisterHotKey`; toggles and focuses the native glass window. |
| Search interface | In progress | Installed-app discovery and fuzzy ranking exist, but text input/result rendering and click/keyboard launch UX are not yet drawn. Launcher is not classified complete. |
| Application launch | Implemented, awaiting CI | `ShellExecuteW` launches selected `.lnk`/executable. Not connected to a visible result list yet. |
| File search | Implemented, awaiting CI | SQLite FTS5 index and WalkDir indexing. Not connected to launcher UI. |
| File manager operations | Implemented, awaiting CI | Enumeration, copy, rename/move, directory create and permanent delete have tests. Recycle Bin, queues, conflict UI, tabs/splits and large-folder virtualized UI remain. |
| File preview | In progress | Text/image/metadata dispatch works. PDF, Office, media, archive and isolated worker previews remain. |
| Dock | In progress | Persistent model, pinning and reorder logic exist. Native AppBar/window UI, running app detection and thumbnails remain. |
| Dynamic Top Notch | In progress | State machine and spring convergence exist. Native rendered surface/live activity adapters remain. |
| Task manager | In progress | Real process snapshots, CPU/memory and end-process exist. Confirmation UI, GPU engines, signatures, services/startup views and graphs remain. |
| Window manager | In progress | Zone generation and real `MoveWindow` snap exist. Drag overlay, global shortcuts, multi-monitor layouts and workspace restoration remain. |
| Widgets | In progress | 72 definitions are registered. Exactly 7 data providers are functional (CPU, RAM, uptime, disk, upload, download, clock). Zero widgets are classified completed because the graphical widget surface is not implemented. Remaining 65 providers plus all widget UI/configuration are required. |
| Settings | In progress | Config import/export and persistence exist. Native settings window and live previews remain. |
| Extensions | In progress | Typed manifest parsing/validation and permissions exist. Out-of-process host, IPC sandbox, marketplace/install/update UX and SDK docs remain. |
| Automation | In progress | Trigger/action/rule model and emergency-disable state exist. Watchers, scheduler, execution history, consent UI and secure executor remain. |
| Security | In progress | SHA-256, constant-time compare and argument-safe process spawn exist. WinVerifyTrust, Credential Manager and restricted IPC remain. |
| Updater | In progress | Version comparison and SHA-256 download verification exist. Authenticode verification, atomic swap and rollback remain. |
| Crash recovery | In progress | In-process work-area RAII restoration exists. Independent watchdog helper for hard crashes remains. |
| Installer | Implemented, awaiting CI | Valid WiX v4 per-user MSI source. Clean uninstall behaviour awaits CI/VM validation. |
| Release artifacts | Awaiting CI | Workflow builds `AETHER.exe`, `AETHER.msi`, SHA-256 and actual size report, then uploads one artifact. |
| Performance | Not measured | CI records executable bytes. Startup, memory, CPU, GPU and search latency benchmarks still require a runtime test harness. |

## CI gates

The Windows workflow must pass:

1. `cargo fmt --all -- --check`
2. `cargo test --workspace --target x86_64-pc-windows-msvc`
3. `cargo build --workspace --release --target x86_64-pc-windows-msvc`
4. WiX v4 MSI build
5. SHA-256 and actual executable-size generation
6. Artifact upload

## Immediate implementation sequence

1. Repair all Windows CI compilation failures until green.
2. Add Windows Graphics Capture and feed the captured backdrop into the existing shader SRV without recursive capture.
3. Add DirectWrite input/result rendering and connect fuzzy app/file search to keyboard selection and `ShellExecuteW`.
4. Build native virtualized file-manager tabs/splits and queued filesystem operations.
5. Render dock, notch and the first seven widgets through the shared renderer; only then mark those individual widgets complete.
6. Add independent watchdog process, Authenticode verification and update rollback.
