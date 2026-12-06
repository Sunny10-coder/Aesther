# AETHER OS development status

Updated: 2026-12-07 02:55 (Asia/Dubai). Version 0.2.0.

## Verification definitions

- **CI verified:** compiled and unit-tested by the Windows Build workflow on a GitHub-hosted `windows-latest` x64 runner.
- **CI behaviour verified:** the workflow installed the MSI, ran the real executable and asserted on its diagnostic output. Stronger than compilation, weaker than desktop observation.
- **Runtime demonstrated:** observed working by a person on an interactive Windows 11 desktop with a GPU and a logged-in session. **Nothing has reached this level.**

A registered widget name is not a completed widget. A shader file is not refraction. A hotkey alone is not a launcher. A green build is not a usable application.

## This session: making the application installable and usable

The user reported that after a successful build the application was not installable or usable: it started invisibly, had no way to be reached, and offered no diagnosis when something failed. The following were implemented.

### Startup is now visible

`AETHER.exe` with no arguments shows the launcher window immediately and centres it on the primary monitor. It no longer starts hidden waiting for a hotkey that may never have registered.

- `--background` starts hidden in the tray, for sign-in autostart.
- `--smoke-test` initialises everything, logs each milestone, renders and presents one frame, then exits 0 (or 2 on failure). No dialogs. This is what CI asserts against.
- A second instance does not start a second copy; it locates the existing window by class name and posts `WM_SHOW_LAUNCHER` to it.

### Notification area icon

`Shell_NotifyIconW` adds a tray icon with a right-click menu: Open Launcher, Settings, Open Diagnostic Logs, Exit. Left-click opens the launcher. The icon is removed on `WM_NCDESTROY`. If the shell refuses the icon, startup continues and the failure is logged; it is not fatal.

### Shortcut registration no longer silently fails

`register_launcher_hotkey` tries, in order: Alt+Space (if enabled), the configured `fallback_hotkey`, Ctrl+Alt+Space, Win+Alt+A. The first that registers wins and is recorded in `config.toml` as `active_hotkey`. `parse_hotkey` understands Ctrl/Alt/Win plus a letter, digit or Space, and has unit tests. If every candidate fails, the application still starts and the UI footer says so in plain words. The active shortcut is always shown in the launcher footer.

### Persistent diagnostics

Every run appends to `%APPDATA%\AETHER\logs\aether.log` with the version, a unix timestamp and the command line. The log rotates to `aether.old.log` past 2 MB. Milestones logged: window created, renderer initialized (with adapter kind), applications and files indexed, first frame rendered, launcher ready, exit code. Reachable from the tray menu.

### Initialization failures are shown, not swallowed

A fatal error in `run()` produces a `MessageBoxW` naming the error and the full path of the diagnostic log. Suppressed in `--smoke-test` so CI never hangs on a modal dialog.

### Rendering fallbacks

`Renderer::create_device` tries `D3D_DRIVER_TYPE_HARDWARE`, then `D3D_DRIVER_TYPE_WARP`, logging each attempt, and only errors when both fail. The backdrop texture is created pre-filled with an opaque tint, so when `BitBlt` desktop capture is unavailable the glass pass still samples valid pixels instead of undefined memory. Capture failure is a warning, not a startup failure.

### Installer

`packaging/wix/aether.wxs` replaced the one-line per-user stub with a per-machine x64 package at version 0.2.0.0:

- `WixUI_InstallDir` wizard with a licence page and a directory chooser.
- Installs to `C:\Program Files\AETHER OS`, components marked `Bitness="always64"`.
- Start Menu shortcut in an `AETHER OS` folder, removed on uninstall.
- Desktop shortcut controlled by the `INSTALLDESKTOPSHORTCUT` property (default on).
- `MajorUpgrade` with `AllowSameVersionUpgrades` and `Schedule="afterInstallInitialize"`, so reinstalling the same or a newer version upgrades in place rather than installing alongside.
- `Launch` condition blocking non-64-bit Windows.
- The `UpgradeCode` is permanent and must never change.

### CI now tests behaviour, not just compilation

After building the MSI the workflow:

1. Installs it silently with verbose logging.
2. Asserts the payload, Start Menu shortcut and desktop shortcut all exist.
3. Deletes any old log, runs `AETHER.exe --smoke-test` and requires exit code 0.
4. Asserts the diagnostic log contains `window created`, `renderer initialized`, `first frame rendered` and `exit code 0`.
5. Uninstalls and asserts the payload and both shortcuts are gone.

Artifacts are published as three separate packages: `AETHER-Portable-x64` (exe, checksums, size report), `AETHER-Installer-x64` (MSI, checksums) and `AETHER-Diagnostics` (install log, uninstall log, captured startup log).

## Verification state

| Item | Status |
|---|---|
| Workspace compiles, unit tests pass | CI verified through run 21 (commit 7f5bb16, exe 702,976 bytes) |
| Usability batch (this session) | Pending run 26; see Actions for the result |
| MSI installs, payload and shortcuts present | Asserted by CI from this commit onward; first green run confirms |
| Executable starts, creates window, initializes renderer, renders a frame | Asserted via `--smoke-test` from this commit onward |
| MSI uninstalls cleanly | Asserted by CI from this commit onward |
| Anything observed on a real desktop by a person | **Not done** |

The CI runner is headless. It has no GPU and no interactive desktop session, so a passing smoke test proves the code path reaches Present without error on WARP. It does **not** prove the glass looks correct, that the launcher is pleasant to use, or that the tray icon appears where expected. Only running the installer on a real Windows 11 PC proves that.

## Not implemented

- Dock and floating taskbar: no rendered surface.
- Dynamic Top Notch: state machine only, nothing drawn.
- Graphical file manager: no UI. Filesystem operations exist as library functions with tests.
- Graphical task manager: no UI. Process enumeration and metrics exist as library functions.
- Widgets: 3 of 72 have a graphical card (CPU, memory, clock). 7 of 72 have live data providers. The other 65 have neither a UI nor a provider and are not counted as complete.
- Window snapping: zone geometry is implemented and tested, but nothing is rendered and no window is ever moved.
- Control center, desktop profiles, extension host, automation executor, graphical settings, signed updater, independent crash-recovery process: none implemented.
- Everything integration, clipboard history, Windows Settings search, unit conversion, Flow plugin compatibility.
- The optical glass pass samples a real `BitBlt` capture and the HLSL compiles and binds, but no person has looked at the result. Refraction quality is unverified.

## Exact continuation point

1. Read the result of run 26. If red, the likely causes are: `HOT_KEY_MODIFIERS` bitwise-or type in `parse_hotkey`, `FindWindowW` return type (`Result<HWND>` in windows 0.58), `MessageBoxW` return comparison with `IDOK`, or the `Bitness` attribute on WiX v4 components.
2. When green, download `AETHER-Installer-x64`, install on a real Windows 11 x64 PC, and record what actually happens: does the window appear, does the glass look like glass, does the tray icon show, does the shortcut work, do apps launch. That observation is the first entry in this file that can be called "runtime demonstrated".
3. Next implementation batch, in order: the dock as a second DirectComposition surface reusing `Renderer`; then the Dynamic Top Notch with media and battery states; then the graphical task manager, which has the most library code already written and needs only a UI.
