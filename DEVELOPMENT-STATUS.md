# AETHER OS development status

Updated: 2026-12-07 01:25 (Asia/Dubai).

## Verification definitions

- **CI verified:** compiled and unit-tested by the Windows Build workflow on a GitHub-hosted `windows-latest` x64 runner.
- **Code committed, CI pending:** concrete implementation is on `main`; no green run covers it yet.
- **Runtime demonstrated:** observed working on an interactive Windows desktop. CI compilation alone is not runtime demonstration. Nothing in this repository has reached this level yet.

A registered widget name is not a completed widget. A shader file is not refraction. A hotkey alone is not a launcher.

## CI verified (run 15, commit 28221d0)

https://github.com/Sunny10-coder/Aesther/actions/runs/47697527188

- All 20 crates compile; all unit tests pass.
- `AETHER.exe` = 684,544 bytes (0.653 MB). Target is about 8 MB.
- WiX 4.0.5 MSI built; artifact `AETHER-Windows-x64` uploaded with `AETHER.exe`, `AETHER.msi`, `SHA256SUMS.txt`, `performance.txt`.
- Direct2D/DirectWrite text and panels draw on the same DXGI back buffer as the D3D11 glass pass; DirectComposition presents.
- The HLSL glass pass is compiled at runtime (D3DCompile), bound, and samples a live GDI `BitBlt` capture of the desktop region behind the window. The window sets `WDA_EXCLUDEFROMCAPTURE`.
- Launcher: Alt+Space toggle, typed query, ranked rows, Up/Down/Enter/Esc, ShellExecute launch of Start Menu shortcuts.
- CPU, RAM and Clock widget cards with provider data and progress bars.

## Code committed, CI pending (run 19, commit 1981478)

https://github.com/Sunny10-coder/Aesther/actions/runs/47703139268

Commits 926077d, d7b949e (red: missing Cargo features, fixed in 509a34b), 509a34b (green, run 18), 1981478 (pending).

- `aether-launcher::providers`: one query fans out to calculator (`+ - * / ^ %`, parentheses, unary minus; rejects bare numbers, division by zero, unbalanced parens), Start Menu apps, an in-memory index of Desktop/Documents/Downloads (depth 3, 20k cap, junctions not followed), and `>` prefixed commands (program and arguments passed separately to ShellExecute, never through cmd.exe). 6 unit tests, including a real-directory index test.
- `aether-launcher::extract_icon_bgra`: `SHGetFileInfoW` + `DrawIconEx` into a 32-bit DIB, alpha normalised for legacy icons. 2 unit tests on the alpha path.
- Renderer: Direct2D render target is now created once per back buffer (not every frame) and torn down before `ResizeBuffers`; shell icons are converted to cached `ID2D1Bitmap`s and drawn in result rows; glyph tiles are the fallback when no icon exists.
- Shell: results come from `ProviderSet`; Enter on a calculator row copies the answer to the clipboard (`OpenClipboard`/`SetClipboardData` CF_UNICODETEXT); failed activations show the error in the footer instead of silently doing nothing.

If run 19 is red, the most likely culprits are: `SHGetFileInfoW` parameter form (`Option<*mut SHFILEINFOW>`), `DrawIconEx` return type, `GlobalLock`/`GlobalUnlock` signatures, `HANDLE(mem.0)` construction, or `ID2D1RenderTarget::CreateBitmap` argument form in windows 0.58.

## Not complete

- Runtime demonstration of anything above on an interactive Windows 11 session.
- Everything search integration, clipboard history search, Windows Settings search, unit conversion, Flow plugin compatibility.
- Spring animations, shape morphing, runtime switching of the 12 presets (only `LiquidGlass` is applied; `params_for` covers all 12 but nothing calls it with another preset).
- Widgets: 3 of 72 have a graphical interface; 7 of 72 have live providers. None are placeable on the desktop.
- Dock, Dynamic Top Notch, graphical file manager, graphical task manager, window snapping, control center, profiles, extension host, automation executor, settings UI, signed updater, independent crash-recovery process.

## Exact continuation point

1. Read run 19 logs. If red, fix `windows` 0.58 binding errors in `aether-launcher` (icon extraction) and `aether-shell` (clipboard) and push.
2. Once green, record the measured exe size here.
3. Next batch: runtime preset switching (Ctrl+1..9 in the launcher as a visible test surface), spring-interpolated show/hide via DirectComposition animations, then the dock crate's first rendered surface reusing `Renderer`.
