#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Native interactive launcher shell. Alt+Space opens a DirectComposition window;
//! WM_CHAR drives ranked search across apps, files, calculator and commands;
//! arrows select, Enter activates, Esc closes, Ctrl+Left/Right switch presets.

use aether_core::tokens::{GlassParams, GlassPreset, Spring};
use aether_core::AetherError;
use aether_launcher::{LaunchResult, ProviderSet, ResultKind};
use aether_renderer::{Renderer, UiFrame, UiResult, WidgetCard};
use aether_widgets::Providers;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, SetFocus, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT, VK_BACK,
    VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const HOTKEY_LAUNCHER: i32 = 1;
const FRAME_TIMER: usize = 1;
const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
const MAX_RESULTS: usize = 7;
const CF_UNICODETEXT: u32 = 13;
/// Spring angular frequency for reveal/dismiss (rad/s). 22 settles in ~250 ms.
const REVEAL_OMEGA: f32 = 22.0;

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
    /// Window is shown and accepting input (may still be animating in).
    visible: bool,
    /// Dismiss animation is running; window hides when the spring settles.
    dismissing: bool,
    widgets: Providers,
    status: String,
    status_until: Option<Instant>,
}

fn win(e: windows::core::Error) -> AetherError {
    AetherError::Windows(e.code().0 as u32)
}

fn main() {
    tracing_subscriber::fmt().with_env_filter("info").init();
    let _guard = aether_watchdog::WorkAreaGuard::capture().ok();
    if let Err(e) = unsafe { run() } {
        tracing::error!("AETHER failed: {e}");
    }
}

unsafe fn run() -> aether_core::Result<()> {
    let module = GetModuleHandleW(PCWSTR::null()).map_err(win)?;
    let instance: HINSTANCE = module.into();
    let class_name = w!("AetherNativeGlassWindow");
    let class = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        hInstance: instance,
        lpszClassName: class_name,
        hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(win(windows::core::Error::from_win32()));
    }
    let hwnd = CreateWindowExW(
        WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        class_name,
        w!("AETHER"),
        WS_POPUP,
        200,
        120,
        WIDTH as i32,
        HEIGHT as i32,
        HWND::default(),
        HMENU::default(),
        instance,
        None,
    )
    .map_err(win)?;
    if let Err(e) = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) {
        tracing::warn!("capture exclusion unavailable: {e}");
    }
    let mut renderer = Renderer::new(hwnd, WIDTH, HEIGHT)?;
    renderer.set_icon_source(aether_launcher::extract_icon_bgra);
    let preset = GlassPreset::LiquidGlass;
    let params = aether_glass::params_for(preset);
    let providers = ProviderSet::new();
    tracing::info!(
        "launcher indexed {} applications and {} user files",
        providers.app_count(),
        providers.file_count()
    );
    let now = Instant::now();
    let mut state = Box::new(ShellState {
        renderer,
        preset,
        params,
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
    });
    refresh_results(&mut state);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
    if let Err(e) = RegisterHotKey(hwnd, HOTKEY_LAUNCHER, MOD_ALT | MOD_NOREPEAT, VK_SPACE.0 as u32) {
        tracing::warn!("Alt+Space unavailable (in use by another application): {e}");
    }
    SetTimer(hwnd, FRAME_TIMER, 8, None);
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
            "\u{2191}\u{2193} select    Enter open    > command    Ctrl+\u{2190}\u{2192} material ({})    Esc close",
            s.preset.name()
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
        tracing::warn!("capture: {e}");
    }
    s.last_capture = Instant::now();
    s.last_frame = Instant::now();
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetFocus(hwnd);
}

/// Start the dismiss spring; the window is hidden once it settles.
fn dismiss(s: &mut ShellState) {
    s.visible = false;
    s.dismissing = true;
    s.reveal.target = 0.0;
}

unsafe fn finish_dismiss(hwnd: HWND, s: &mut ShellState) {
    s.dismissing = false;
    s.query.clear();
    s.selected = 0;
    s.status.clear();
    s.status_until = None;
    refresh_results(s);
    let _ = ShowWindow(hwnd, SW_HIDE);
}

fn apply_preset(s: &mut ShellState, preset: GlassPreset) {
    s.preset = preset;
    let mut p = aether_glass::params_for(preset);
    p.time = s.params.time;
    p.reveal = s.params.reveal;
    s.params = p;
    set_status(s, format!("Material: {}", preset.name()), Duration::from_secs(2));
}

/// Place UTF-16 text on the Windows clipboard. Ownership of the global block
/// transfers to the clipboard on success.
unsafe fn copy_to_clipboard(hwnd: HWND, text: &str) -> aether_core::Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    OpenClipboard(hwnd).map_err(win)?;
    let result = (|| {
        EmptyClipboard().map_err(win)?;
        let mem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(win)?;
        let dst = GlobalLock(mem);
        if dst.is_null() {
            return Err(AetherError::Unavailable("GlobalLock failed".into()));
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst as *mut u16, wide.len());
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
        Ok(()) => dismiss(s),
        Err(e) => {
            tracing::error!("activate failed for {}: {e}", r.title);
            set_status(s, format!("Could not open {}: {e}", r.title), Duration::from_secs(4));
        }
    }
}

unsafe fn ctrl_down() -> bool {
    (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0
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
                    if !s.visible {
                        return LRESULT(0);
                    }
                    if let Some(c) = char::from_u32(wp.0 as u32) {
                        if !c.is_control() {
                            s.query.push(c);
                            s.selected = 0;
                            s.status.clear();
                            refresh_results(s);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                if let Some(s) = state_mut(hwnd) {
                    if !s.visible {
                        return LRESULT(0);
                    }
                    let key = wp.0 as u16;
                    if key == VK_BACK.0 {
                        s.query.pop();
                        s.selected = 0;
                        s.status.clear();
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
                LRESULT(0)
            }
            WM_TIMER => {
                if let Some(s) = state_mut(hwnd) {
                    if s.visible || s.dismissing {
                        let now = Instant::now();
                        let dt = now.duration_since(s.last_frame).as_secs_f32();
                        s.last_frame = now;
                        s.params.reveal = s.reveal.step(dt);
                        if s.dismissing && s.reveal.settled() {
                            finish_dismiss(hwnd, s);
                            return LRESULT(0);
                        }
                        if s.visible && s.last_capture.elapsed() > Duration::from_millis(250) {
                            if let Err(e) = s.renderer.capture_backdrop() {
                                tracing::warn!("capture: {e}");
                            }
                            s.last_capture = now;
                        }
                        s.params.time = s.started.elapsed().as_secs_f32();
                        let ui = frame(s);
                        if let Err(e) = s.renderer.render(s.params, &ui) {
                            tracing::error!("render: {e}");
                        }
                    }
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
                    drop(Box::from_raw(p));
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
