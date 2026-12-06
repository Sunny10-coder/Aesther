#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! AETHER.exe: native launcher host.
//!
//! Startup behaviour:
//! - Manual start (Start Menu, desktop, double-click): the launcher window is
//!   shown immediately, so the app never appears to start invisibly.
//! - First run additionally shows a welcome dialog explaining the shortcut
//!   and tray icon.
//! - `--background`: start hidden in the tray (for sign-in autostart).
//! - `--smoke-test`: initialise every subsystem, log the result and exit with
//!   code 0 (success) or 2 (initialisation failure). No dialogs. Used by CI.
//! - A second instance does not start; it asks the running one to show itself.
//!
//! Failures in optional pieces (tray icon, global hotkey, desktop capture)
//! are logged and reported in the UI but never prevent startup.

mod diagnostics;

use aether_core::config::Config;
use aether_core::tokens::{GlassParams, GlassPreset, Spring};
use aether_core::AetherError;
use aether_launcher::{LaunchResult, ProviderSet, ResultKind};
use aether_renderer::{Renderer, UiFrame, UiResult, WidgetCard};
use aether_widgets::Providers;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, SetFocus, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT,
    MOD_CONTROL, MOD_NOREPEAT, MOD_WIN, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const HOTKEY_LAUNCHER: i32 = 1;
const FRAME_TIMER: usize = 1;
const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
const MAX_RESULTS: usize = 7;
const CF_UNICODETEXT: u32 = 13;
const REVEAL_OMEGA: f32 = 22.0;

const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW_LAUNCHER: u32 = WM_APP + 2;
const MENU_OPEN: u32 = 1001;
const MENU_SETTINGS: u32 = 1002;
const MENU_LOGS: u32 = 1003;
const MENU_EXIT: u32 = 1004;

const EXIT_OK: i32 = 0;
const EXIT_INIT_FAILED: i32 = 2;

struct ShellState {
    renderer: Renderer,
    preset: GlassPreset,
    params: GlassParams,
    reveal: Spring,
    started: Instant,
    last_frame: Instant,
    last_capture: Instant,
    providers: ProviderSet,
    query: String,
    results: Vec<LaunchResult>,
    selected: usize,
    visible: bool,
    dismissing: bool,
    widgets: Providers,
    status: String,
    status_until: Option<Instant>,
    config: Config,
    hotkey_name: String,
    tray: Option<NOTIFYICONDATAW>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StartMode {
    Interactive,
    Background,
    SmokeTest,
}

fn win(e: windows::core::Error) -> AetherError {
    AetherError::Windows(e.code().0 as u32)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn start_mode() -> StartMode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--smoke-test") {
        StartMode::SmokeTest
    } else if args.iter().any(|a| a == "--background") {
        StartMode::Background
    } else {
        StartMode::Interactive
    }
}

fn main() {
    let log = diagnostics::initialize();
    let mode = start_mode();
    if let Some(p) = &log {
        tracing::info!("diagnostic log: {}", p.display());
    }
    let _guard = aether_watchdog::WorkAreaGuard::capture().ok();
    let code = match unsafe { run(mode) } {
        Ok(()) => EXIT_OK,
        Err(e) => {
            tracing::error!("fatal initialization failure: {e}");
            if mode != StartMode::SmokeTest {
                let where_log = log
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "unavailable".into());
                unsafe {
                    fatal_dialog(&format!(
                        "AETHER could not start.\n\n{e}\n\nA diagnostic log was written to:\n{where_log}"
                    ));
                }
            }
            EXIT_INIT_FAILED
        }
    };
    tracing::info!("exit code {code}");
    std::process::exit(code);
}

unsafe fn fatal_dialog(text: &str) {
    let t = wide(text);
    let _ = MessageBoxW(
        HWND::default(),
        PCWSTR(t.as_ptr()),
        w!("AETHER startup error"),
        MB_OK | MB_ICONERROR,
    );
}

unsafe fn add_tray(hwnd: HWND) -> aether_core::Result<NOTIFYICONDATAW> {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: LoadIconW(HINSTANCE::default(), IDI_APPLICATION).unwrap_or_default(),
        ..Default::default()
    };
    let tip: Vec<u16> = "AETHER OS".encode_utf16().collect();
    data.szTip[..tip.len()].copy_from_slice(&tip);
    if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
        Ok(data)
    } else {
        Err(AetherError::Unavailable("notification area icon could not be added".into()))
    }
}

unsafe fn tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN as usize, w!("Open Launcher"));
    let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS as usize, w!("Settings"));
    let _ = AppendMenuW(menu, MF_STRING, MENU_LOGS as usize, w!("Open Diagnostic Logs"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT as usize, w!("Exit"));
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD, p.x, p.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
    if cmd.0 != 0 {
        let _ = PostMessageW(hwnd, WM_COMMAND, WPARAM(cmd.0 as usize), LPARAM(0));
    }
}

fn open_folder(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    if let Err(e) = std::process::Command::new("explorer.exe").arg(path).spawn() {
        tracing::warn!("could not open {}: {e}", path.display());
    }
}

unsafe fn show_settings(hwnd: HWND, s: &ShellState) {
    let dir = Config::directory();
    let text = wide(&format!(
        "AETHER {}\n\nActive launcher shortcut: {}\nFallback shortcut setting: {}\nGlass material: {}\nRenderer: {:?}\n\nSettings file:\n{}\n\nThe full graphical settings app is not built yet. Edit config.toml and restart AETHER. Select OK to open the settings folder.",
        aether_core::VERSION,
        s.hotkey_name,
        s.config.fallback_hotkey,
        s.preset.name(),
        s.renderer.adapter_kind(),
        dir.join("config.toml").display()
    ));
    let r = MessageBoxW(hwnd, PCWSTR(text.as_ptr()), w!("AETHER Settings"), MB_OKCANCEL | MB_ICONINFORMATION);
    if r == IDOK {
        let _ = s.config.save();
        open_folder(&dir);
    }
}

fn parse_hotkey(spec: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = MOD_NOREPEAT;
    let mut key = None;
    for part in spec.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "win" | "windows" => mods |= MOD_WIN,
            "space" => key = Some(VK_SPACE.0 as u32),
            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) => {
                key = Some(k.to_ascii_uppercase().as_bytes()[0] as u32)
            }
            _ => return None,
        }
    }
    if mods == MOD_NOREPEAT {
        return None;
    }
    key.map(|k| (mods, k))
}

/// Register Alt+Space, then the configured fallback, then fixed safe
/// alternatives. Returns the shortcut actually registered, or None.
unsafe fn register_launcher_hotkey(hwnd: HWND, config: &mut Config) -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    if config.hotkey_alt_space {
        candidates.push("Alt+Space".into());
    }
    candidates.push(config.fallback_hotkey.clone());
    candidates.push("Ctrl+Alt+Space".into());
    candidates.push("Win+Alt+A".into());
    for name in candidates {
        let Some((mods, key)) = parse_hotkey(&name) else {
            tracing::warn!("ignoring invalid shortcut setting '{name}'");
            continue;
        };
        match RegisterHotKey(hwnd, HOTKEY_LAUNCHER, mods, key) {
            Ok(()) => {
                tracing::info!("launcher shortcut registered: {name}");
                config.active_hotkey = name.clone();
                return Some(name);
            }
            Err(e) => tracing::warn!("shortcut {name} unavailable: {e}"),
        }
    }
    None
}

/// If AETHER is already running, ask it to show the launcher and return true.
unsafe fn signal_existing_instance(class_name: PCWSTR) -> bool {
    match FindWindowW(class_name, PCWSTR::null()) {
        Ok(existing) if !existing.is_invalid() => {
            let _ = PostMessageW(existing, WM_SHOW_LAUNCHER, WPARAM(0), LPARAM(0));
            true
        }
        _ => false,
    }
}

unsafe fn run(mode: StartMode) -> aether_core::Result<()> {
    let class_name = w!("AetherNativeGlassWindow");
    if mode != StartMode::SmokeTest && signal_existing_instance(class_name) {
        tracing::info!("another instance is running; asked it to show the launcher");
        return Ok(());
    }

    let module = GetModuleHandleW(PCWSTR::null()).map_err(win)?;
    let instance: HINSTANCE = module.into();
    let class = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        hInstance: instance,
        lpszClassName: class_name,
        hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
        hIcon: LoadIconW(HINSTANCE::default(), IDI_APPLICATION).unwrap_or_default(),
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(win(windows::core::Error::from_win32()));
    }

    // Centre on the primary monitor.
    let sw = GetSystemMetrics(SM_CXSCREEN).max(WIDTH as i32);
    let sh = GetSystemMetrics(SM_CYSCREEN).max(HEIGHT as i32);
    let x = (sw - WIDTH as i32) / 2;
    let y = (sh - HEIGHT as i32) / 3;

    let hwnd = CreateWindowExW(
        WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        class_name,
        w!("AETHER"),
        WS_POPUP,
        x,
        y,
        WIDTH as i32,
        HEIGHT as i32,
        HWND::default(),
        HMENU::default(),
        instance,
        None,
    )
    .map_err(win)?;
    tracing::info!("window created");

    if let Err(e) = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) {
        tracing::warn!("capture exclusion unavailable: {e}");
    }

    let mut renderer = match Renderer::new(hwnd, WIDTH, HEIGHT) {
        Ok(r) => r,
        Err(e) => {
            let _ = DestroyWindow(hwnd);
            return Err(e);
        }
    };
    tracing::info!("renderer initialized on {:?} adapter", renderer.adapter_kind());
    renderer.set_icon_source(aether_launcher::extract_icon_bgra);

    let providers = ProviderSet::new();
    tracing::info!(
        "indexed {} applications and {} user files",
        providers.app_count(),
        providers.file_count()
    );

    let mut config = Config::load();
    let first_run = config.show_welcome;
    let hotkey = register_launcher_hotkey(hwnd, &mut config);
    let hotkey_name = hotkey.clone().unwrap_or_else(|| "none (use tray icon)".into());

    let tray = match add_tray(hwnd) {
        Ok(t) => Some(t),
        Err(e) => {
            tracing::warn!("{e}");
            None
        }
    };

    let preset = GlassPreset::ALL
        .iter()
        .copied()
        .find(|p| p.name() == config.glass_preset_name())
        .unwrap_or(GlassPreset::LiquidGlass);
    let now = Instant::now();
    let mut state = Box::new(ShellState {
        renderer,
        preset,
        params: aether_glass::params_for(preset),
        reveal: Spring::new(0.0, REVEAL_OMEGA),
        started: now,
        last_frame: now,
        last_capture: now,
        providers,
        query: String::new(),
        results: Vec::new(),
        selected: 0,
        visible: false,
        dismissing: false,
        widgets: Providers::new(),
        status: String::new(),
        status_until: None,
        config,
        hotkey_name,
        tray,
    });
    refresh_results(&mut state);

    // Render one complete frame before reporting readiness, so the smoke
    // test exercises the glass pass, Direct2D text and Present.
    let ui = frame(&mut state);
    state.params.reveal = 1.0;
    let first_frame = state.renderer.render(state.params, &ui);
    state.params.reveal = 0.0;
    match &first_frame {
        Ok(()) => tracing::info!("first frame rendered"),
        Err(e) => tracing::error!("first frame failed: {e}"),
    }

    if hotkey.is_none() {
        set_status(
            &mut state,
            "No launcher shortcut could be registered. Use the tray icon or set fallback_hotkey in config.toml.".into(),
            Duration::from_secs(10),
        );
    } else if state.hotkey_name != "Alt+Space" {
        set_status(
            &mut state,
            format!("Alt+Space is used by another app. Launcher shortcut: {}", state.hotkey_name),
            Duration::from_secs(8),
        );
    }

    tracing::info!(
        "launcher ready: shortcut={}, tray={}, mode={}",
        state.hotkey_name,
        state.tray.is_some(),
        match mode {
            StartMode::Interactive => "interactive",
            StartMode::Background => "background",
            StartMode::SmokeTest => "smoke-test",
        }
    );

    if mode == StartMode::SmokeTest {
        let _ = UnregisterHotKey(hwnd, HOTKEY_LAUNCHER);
        if let Some(t) = &state.tray {
            let _ = Shell_NotifyIconW(NIM_DELETE, t);
        }
        drop(state);
        let _ = DestroyWindow(hwnd);
        return first_frame;
    }

    let welcome_text = if first_run {
        Some(wide(&format!(
            "Welcome to AETHER OS.\n\nOpen the launcher at any time with {}.\nType to search apps and files, use the arrow keys to select, Enter to open and Esc to close. Type 2+2 for the calculator or >program to run a command.\n\nAETHER keeps running in the notification area. Right-click its tray icon for Open Launcher, Settings, logs and Exit.",
            state.hotkey_name
        )))
    } else {
        None
    };
    state.config.show_welcome = false;
    if let Err(e) = state.config.save() {
        tracing::warn!("could not save configuration: {e}");
    }

    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
    SetTimer(hwnd, FRAME_TIMER, 8, None);

    // The welcome dialog is shown before the launcher, so it cannot steal
    // focus from the launcher and trigger an immediate dismiss.
    if let Some(text) = welcome_text {
        let _ = MessageBoxW(
            HWND::default(),
            PCWSTR(text.as_ptr()),
            w!("Welcome to AETHER OS"),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
    if mode == StartMode::Interactive {
        if let Some(s) = state_mut(hwnd) {
            show(hwnd, s);
        }
    }

    let mut m = MSG::default();
    while GetMessageW(&mut m, HWND::default(), 0, 0).as_bool() {
        let _ = TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    Ok(())
}

unsafe fn state_mut<'a>(hwnd: HWND) -> Option<&'a mut ShellState> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ShellState).as_mut()
}

fn refresh_results(s: &mut ShellState) {
    s.results = s.providers.query(&s.query, MAX_RESULTS);
    if s.selected >= s.results.len() {
        s.selected = 0;
    }
}

fn glyph_for(r: &LaunchResult) -> String {
    match &r.kind {
        ResultKind::Calculator(_) => "=".into(),
        ResultKind::Command(_) => ">".into(),
        _ => r.title.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default(),
    }
}

fn set_status(s: &mut ShellState, text: String, ttl: Duration) {
    s.status = text;
    s.status_until = Some(Instant::now() + ttl);
}

fn frame(s: &mut ShellState) -> UiFrame {
    if s.status_until.is_some_and(|t| Instant::now() > t) {
        s.status.clear();
        s.status_until = None;
    }
    let results = s
        .results
        .iter()
        .map(|r| UiResult {
            title: r.title.clone(),
            detail: r.detail.clone(),
            icon: r.icon_path().map(|p| p.to_path_buf()),
            glyph: glyph_for(r),
        })
        .collect();
    let cards = s.widgets.core_cards();
    let footer = if s.status.is_empty() {
        format!(
            "\u{2191}\u{2193} select   Enter open   Esc close   Ctrl+\u{2190}\u{2192} material: {}   Shortcut: {}",
            s.preset.name(),
            s.hotkey_name
        )
    } else {
        s.status.clone()
    };
    UiFrame {
        query: s.query.clone(),
        placeholder: "Search apps, files, or type 2+2\u{2026}".into(),
        results,
        selected: s.selected,
        widgets: vec![
            WidgetCard { title: "CPU".into(), value: cards[0].0.clone(), fraction: cards[0].1 },
            WidgetCard { title: "MEMORY".into(), value: cards[1].0.clone(), fraction: cards[1].1 },
            WidgetCard { title: "LOCAL TIME".into(), value: cards[2].0.clone(), fraction: cards[2].1 },
        ],
        footer,
    }
}

unsafe fn show(hwnd: HWND, s: &mut ShellState) {
    s.visible = true;
    s.dismissing = false;
    s.reveal.target = 1.0;
    if let Err(e) = s.renderer.capture_backdrop() {
        tracing::warn!("capture fallback active: {e}");
    }
    s.last_capture = Instant::now();
    s.last_frame = Instant::now();
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetFocus(hwnd);
}

fn dismiss(s: &mut ShellState) {
    s.visible = false;
    s.dismissing = true;
    s.reveal.target = 0.0;
}

unsafe fn finish_dismiss(hwnd: HWND, s: &mut ShellState) {
    s.dismissing = false;
    s.query.clear();
    s.selected = 0;
    refresh_results(s);
    let _ = ShowWindow(hwnd, SW_HIDE);
}

fn apply_preset(s: &mut ShellState, preset: GlassPreset) {
    s.preset = preset;
    let mut p = aether_glass::params_for(preset);
    p.time = s.params.time;
    p.reveal = s.params.reveal;
    s.params = p;
    s.config.glass_preset = preset.name().to_string();
    set_status(s, format!("Material: {}", preset.name()), Duration::from_secs(2));
}

unsafe fn copy_to_clipboard(hwnd: HWND, text: &str) -> aether_core::Result<()> {
    let data: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    OpenClipboard(hwnd).map_err(win)?;
    let result = (|| {
        EmptyClipboard().map_err(win)?;
        let mem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2).map_err(win)?;
        let dst = GlobalLock(mem);
        if dst.is_null() {
            return Err(AetherError::Unavailable("GlobalLock failed".into()));
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), dst as *mut u16, data.len());
        let _ = GlobalUnlock(mem);
        SetClipboardData(CF_UNICODETEXT, HANDLE(mem.0)).map_err(win)?;
        Ok(())
    })();
    let _ = CloseClipboard();
    result
}

unsafe fn activate_selected(hwnd: HWND, s: &mut ShellState) {
    let Some(r) = s.results.get(s.selected).cloned() else { return };
    let outcome = match &r.kind {
        ResultKind::Calculator(answer) => copy_to_clipboard(hwnd, answer),
        _ => s.providers.activate(&r),
    };
    match outcome {
        Ok(()) => {
            tracing::info!("activated {}", r.title);
            dismiss(s);
        }
        Err(e) => {
            tracing::error!("activate failed for {}: {e}", r.title);
            set_status(s, format!("Could not open {}: {e}", r.title), Duration::from_secs(4));
        }
    }
}

unsafe fn ctrl_down() -> bool {
    (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0
}

unsafe fn handle_key(hwnd: HWND, s: &mut ShellState, key: u16) {
    if key == VK_BACK.0 {
        s.query.pop();
        s.selected = 0;
        refresh_results(s);
    } else if key == VK_DOWN.0 {
        if !s.results.is_empty() {
            s.selected = (s.selected + 1).min(s.results.len() - 1);
        }
    } else if key == VK_UP.0 {
        s.selected = s.selected.saturating_sub(1);
    } else if key == VK_RIGHT.0 && ctrl_down() {
        apply_preset(s, s.preset.next());
    } else if key == VK_LEFT.0 && ctrl_down() {
        apply_preset(s, s.preset.previous());
    } else if key == VK_RETURN.0 {
        activate_selected(hwnd, s);
    } else if key == VK_ESCAPE.0 {
        dismiss(s);
    }
}

unsafe fn on_timer(hwnd: HWND, s: &mut ShellState) {
    if !(s.visible || s.dismissing) {
        return;
    }
    let now = Instant::now();
    let dt = now.duration_since(s.last_frame).as_secs_f32();
    s.last_frame = now;
    s.params.reveal = s.reveal.step(dt);
    if s.dismissing && s.reveal.settled() {
        finish_dismiss(hwnd, s);
        return;
    }
    if s.visible && s.last_capture.elapsed() > Duration::from_millis(250) {
        if let Err(e) = s.renderer.capture_backdrop() {
            tracing::warn!("capture fallback: {e}");
        }
        s.last_capture = now;
    }
    s.params.time = s.started.elapsed().as_secs_f32();
    let ui = frame(s);
    if let Err(e) = s.renderer.render(s.params, &ui) {
        tracing::error!("render: {e}");
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_HOTKEY if wp.0 as i32 == HOTKEY_LAUNCHER => {
                if let Some(s) = state_mut(hwnd) {
                    if s.visible {
                        dismiss(s);
                    } else {
                        show(hwnd, s);
                    }
                }
                LRESULT(0)
            }
            WM_SHOW_LAUNCHER => {
                if let Some(s) = state_mut(hwnd) {
                    show(hwnd, s);
                }
                LRESULT(0)
            }
            WM_TRAY => {
                let event = (lp.0 as u32) & 0xffff;
                if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                    tray_menu(hwnd);
                } else if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                    if let Some(s) = state_mut(hwnd) {
                        show(hwnd, s);
                    }
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let id = (wp.0 & 0xffff) as u32;
                if id == MENU_OPEN {
                    if let Some(s) = state_mut(hwnd) {
                        show(hwnd, s);
                    }
                } else if id == MENU_SETTINGS {
                    if let Some(s) = state_mut(hwnd) {
                        show_settings(hwnd, s);
                    }
                } else if id == MENU_LOGS {
                    open_folder(&Config::log_directory());
                } else if id == MENU_EXIT {
                    tracing::info!("exit requested from tray");
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_ACTIVATE => {
                if (wp.0 & 0xffff) == 0 {
                    if let Some(s) = state_mut(hwnd) {
                        if s.visible {
                            dismiss(s);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_CHAR => {
                if let Some(s) = state_mut(hwnd) {
                    if s.visible {
                        if let Some(c) = char::from_u32(wp.0 as u32) {
                            if !c.is_control() {
                                s.query.push(c);
                                s.selected = 0;
                                refresh_results(s);
                            }
                        }
                    }
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                if let Some(s) = state_mut(hwnd) {
                    if s.visible {
                        handle_key(hwnd, s, wp.0 as u16);
                    }
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if let Some(s) = state_mut(hwnd) {
                    on_timer(hwnd, s);
                }
                LRESULT(0)
            }
            WM_SIZE => {
                if let Some(s) = state_mut(hwnd) {
                    let w = ((lp.0 as u32) & 0xffff).max(1);
                    let h = (((lp.0 as u32) >> 16) & 0xffff).max(1);
                    if let Err(e) = s.renderer.resize(w, h) {
                        tracing::error!("resize: {e}");
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let _ = KillTimer(hwnd, FRAME_TIMER);
                let _ = UnregisterHotKey(hwnd, HOTKEY_LAUNCHER);
                let p = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut ShellState;
                if !p.is_null() {
                    let s = Box::from_raw(p);
                    if let Some(t) = &s.tray {
                        let _ = Shell_NotifyIconW(NIM_DELETE, t);
                    }
                    if let Err(e) = s.config.save() {
                        tracing::warn!("could not save configuration on exit: {e}");
                    }
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_hotkey;

    #[test]
    fn parses_supported_shortcuts() {
        assert!(parse_hotkey("Alt+Space").is_some());
        assert!(parse_hotkey("Win+Alt+A").is_some());
        assert!(parse_hotkey("Ctrl+Alt+Space").is_some());
        assert!(parse_hotkey("ctrl + shift + k").is_none());
        assert!(parse_hotkey("A").is_none());
        assert!(parse_hotkey("").is_none());
    }
}
