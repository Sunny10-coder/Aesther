# AETHER OS development status

Updated: 2026-12-06 (after commit e9ea45a)

## Definitions (strict)

- **Demonstrated**: Windows CI compiled it, its tests passed, and where relevant its runtime behaviour was observed on real Windows.
- **Compiles**: Windows CI compiled the code; behaviour not yet demonstrated.
- **Code exists, CI pending**: concrete code is committed; no green Windows CI run yet covers it.
- **In progress**: partial implementation; the specification is not satisfied.
- **Not implemented**: no production implementation exists.

Rules applied to every row:
- A registered widget name is not a completed widget. A completed widget needs a rendered graphical interface and a working data provider.
- A shader file is not implemented optical refraction. Refraction counts only once the shader is compiled, bound, drawn over a live captured desktop backdrop, and observed.
- A registered hotkey is not a completed launcher. The launcher counts only once a search UI appears and applications launch from it.

## CI history (Windows Build workflow, windows-latest x64)

| Run | Commit | Result | Blocking error |
|---|---|---|---|
| 1-6 | up to 865c515 | Failed | `aether-shell`: windows 0.58 parameter types (`Option<HWND>` vs `HWND`), missing `Win32_Graphics_Gdi` feature |
| 7-8 | 12f55ad, f5fa675 | Failed | `aether-shell` now compiles; new first error in `aether-taskmanager`: `refresh_processes` takes 1 argument in sysinfo 0.31.4 |
| 9-10 | 6ec1abd, 71b4cd6 | Failed | Same taskmanager error (fix not yet committed) |
| 11 | e9ea45a | Running at time of writing | Taskmanager arity fixed |

No run has yet produced `AETHER.exe`, `AETHER.msi` or checksums. No executable size has been measured.

## Per-module status

| Module | Status | Evidence and exact remaining work |
|---|---|---|
| Cargo workspace, 20 crates | Compiles (19 of 20 confirmed in run 8 log; taskmanager fixed in e9ea45a) | Await green run 11 |
| aether-core | Compiles | Tokens, config, SQLite store, error types |
| aether-renderer: D3D11 device, composition swapchain, DirectComposition visual | Compiles | Runtime visual not yet observed |
| aether-renderer: HLSL glass pass | Compiles | `D3DCompile` at runtime, VS/PS bound, cbuffer, sampler, SRV bound, 4-vertex strip drawn, `Present1`. Shader compile success at runtime not yet observed |
| Live desktop backdrop sampling | Not implemented | Backdrop is a fixed 2x2 texture. Needs Windows.Graphics.Capture (or DXGI Desktop Duplication) of the region behind the window, excluding AETHER's own windows via `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` |
| Optical refraction (spec section 4) | In progress | Not demonstrated: no live backdrop, not observed |
| Spring animation, shape morphing | Not implemented | Only a time-driven ripple uniform exists |
| aether-glass presets | Compiles | 12 presets map to `GlassParams` |
| aether-shell window + message loop | Compiles | Frameless topmost DComp window, 16 ms render timer, resize handling, state in `GWLP_USERDATA` (no `static mut`) |
| Alt+Space hotkey | Compiles | `RegisterHotKey(MOD_ALT, MOD_NOREPEAT, VK_SPACE)`; toggles window visibility. Not a completed launcher |
| Launcher search UI | Not implemented | No text input, no result list, no text rendering (needs DirectWrite/Direct2D on the DXGI surface) |
| App discovery + fuzzy rank + `ShellExecuteW` launch | Compiles | Start Menu `.lnk` scan; one unit test; not wired to a UI |
| Microsoft Store apps, Everything, file search, calculator, etc. | Not implemented | |
| aether-files | Compiles | Enumeration + copy/move/rename/delete functions; no UI, no tabs/panes, no queue, no Quick Look |
| aether-preview | Compiles | Text/image/metadata dispatch only; no renderer |
| aether-taskmanager | Code exists, CI pending | Process snapshot, end process, memory, global and per-core CPU, 2 tests. No UI |
| aether-widgets | Compiles | 72 definitions registered; 7 providers return live data (CPU, RAM, uptime, disk, net rx, net tx, clock). **0 of 72 widgets complete**: none has a rendered UI |
| aether-dock | Not implemented | Types only; no AppBar, no window enumeration |
| aether-notch | Not implemented | State enum only |
| aether-windowmanager | In progress | Zone geometry only; no snapping, no hooks |
| Control center | Not implemented | |
| Profiles | Not implemented | |
| aether-extensions | In progress | Manifest parsing only; no plugin host |
| aether-automation | In progress | Trigger/action types only; no executor |
| aether-settings | In progress | Import/export only; no UI |
| aether-updater | In progress | Version compare + SHA-256 helpers; no signature verification |
| aether-watchdog | Compiles | In-process RAII guard captures and restores the work area. No separate watchdog process for hard crashes |
| aether-security | Compiles | Redaction and safe argv helpers |
| aether-installer | In progress | WiX v4 per-user MSI definition; never built yet |
| CI workflow | Exists | windows-latest: fmt, test, release build, size + SHA-256, WiX MSI, artifact upload. `AETHER-Setup.exe` bundle not yet defined |

## Next actions, in order

1. Get run 11 (or its successor) fully green, including `cargo test` and MSI build.
2. Record measured `AETHER.exe` size from the CI log here.
3. Add DirectWrite/Direct2D text rendering on the swapchain so the launcher can draw a query field and results.
4. Wire keyboard input (`WM_CHAR`, arrows, Enter, Esc) to `fuzzy_rank` and `launch`.
5. Add Windows.Graphics.Capture backdrop with self-exclusion; replace the 2x2 placeholder texture.
6. Render the first three widgets (CPU, RAM, clock) as glass panels to validate the widget UI path.
