# AETHER OS development status

Updated: 2026-12-07 after native launcher/UI batch.

## Verification definitions

- **CI verified:** compiled and tested by the Windows Build workflow.
- **Code committed, CI pending:** concrete implementation is on `main`; no green CI run covers it yet.
- **Runtime demonstrated:** observed working on an interactive Windows desktop. CI compilation alone is not runtime demonstration.

A registered widget name is not a completed widget. A shader file is not refraction. A hotkey alone is not a launcher.

## Current batch: code committed, CI pending

- Direct2D and DirectWrite are integrated into the same DXGI composition back buffer as D3D11.
- The launcher has a rendered search field, ranked result rows, selection highlight, WM_CHAR input, Backspace, Up/Down, Enter launch and Escape close.
- Application launching uses the existing ShellExecute implementation. Result icons currently use graphical app tiles, not extracted application icons.
- The 2x2 placeholder is removed. A top-down 32-bit GDI desktop capture behind the launcher is uploaded into the D3D11 backdrop texture every 120 ms. The window requests `WDA_EXCLUDEFROMCAPTURE` to avoid recursive capture on supported Windows 11 builds.
- The runtime-compiled and bound HLSL pass samples that live backdrop and applies curved displacement, RGB dispersion, tint and Fresnel highlights.
- CPU, RAM and Clock have real provider-backed Direct2D widget cards. This is 3 of 72 graphical widgets. Interactive desktop placement/configuration remains incomplete.
- The UI uses GPU-backed DirectComposition/D3D11/Direct2D only. No Electron, Chromium or WebView dependency exists.

## Previously verified foundation

- Windows x64 release workspace and tests passed on GitHub `windows-latest`.
- `AETHER.exe` measured 573,440 bytes (0.547 MB) in the verified build.
- WiX 4 MSI generation and artifact upload were independently verified for run 13.
- Native Start Menu discovery, fuzzy ranking, ShellExecute launch, filesystem operations and process telemetry exist.

## Not yet complete

- Interactive Windows runtime observation for this batch, including validation that capture exclusion prevents feedback on all supported builds.
- Real application icon extraction and rendering.
- Filesystem/Everything/calculator/clipboard/command providers in launcher UI.
- Remaining 69 widget graphical interfaces and providers.
- Dock, Dynamic Top Notch, graphical file manager/task manager, snapping, control center, profiles, extension host, automation UI/executor, settings UI, signed updater and independent crash watchdog.

## Exact continuation point

1. Run Windows CI for this commit and repair all binding/signature/compiler errors.
2. Extract shell icons with `SHGetFileInfoW`, convert HICON to a D2D bitmap and replace result tiles.
3. Add launcher provider result enums and wire indexed files, calculator and clipboard.
4. Validate the live backdrop and launcher on an interactive Windows 11 session before changing status to runtime demonstrated.
