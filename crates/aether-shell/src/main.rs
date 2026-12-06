#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Native interactive launcher shell. Alt+Space opens a DirectComposition window;
//! WM_CHAR drives ranked search, arrows select, Enter launches the selected app.

use aether_core::tokens::{GlassParams, GlassPreset};
use aether_core::AetherError;
use aether_renderer::{Renderer, UiFrame, UiResult, WidgetCard};
use aether_widgets::Providers;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, SetFocus, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT, VK_BACK, VK_DOWN,
    VK_ESCAPE, VK_RETURN, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const HOTKEY_LAUNCHER: i32 = 1;
const FRAME_TIMER: usize = 1;
const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
const MAX_RESULTS: usize = 6;

struct ShellState {
    renderer: Renderer,
    params: GlassParams,
    started: Instant,
    last_capture: Instant,
    apps: Vec<aether_launcher::AppEntry>,
    query: String,
    selected: usize,
    visible: bool,
    providers: Providers,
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
    let renderer = Renderer::new(hwnd, WIDTH, HEIGHT)?;
    let params = aether_glass::params_for(GlassPreset::LiquidGlass);
    let apps = aether_launcher::discover_apps();
    tracing::info!("launcher indexed {} applications", apps.len());
    let state = Box::new(ShellState {
        renderer,
        params,
        started: Instant::now(),
        last_capture: Instant::now(),
        apps,
        query: String::new(),
        selected: 0,
        visible: false,
        providers: Providers::new(),
    });
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
    if let Err(e) = RegisterHotKey(hwnd, HOTKEY_LAUNCHER, MOD_ALT | MOD_NOREPEAT, VK_SPACE.0 as u32) {
        tracing::warn!("Alt+Space unavailable (in use by another application): {e}");
    }
    SetTimer(hwnd, FRAME_TIMER, 16, None);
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

fn result_count(s: &ShellState) -> usize {
    aether_launcher::fuzzy_rank(&s.query, &s.apps).len().min(MAX_RESULTS)
}

fn frame(s: &mut ShellState) -> UiFrame {
    let ranked = aether_launcher::fuzzy_rank(&s.query, &s.apps);
    let results = ranked
        .iter()
        .take(MAX_RESULTS)
        .map(|a| UiResult { title: a.name.clone(), detail: a.target.to_string_lossy().into_owned() })
        .collect();
    let cards = s.providers.core_cards();
    UiFrame {
        query: s.query.clone(),
        results,
        selected: s.selected,
        widgets: vec![
            WidgetCard { title: "CPU".into(), value: cards[0].0.clone(), fraction: cards[0].1 },
            WidgetCard { title: "MEMORY".into(), value: cards[1].0.clone(), fraction: cards[1].1 },
            WidgetCard { title: "LOCAL TIME".into(), value: cards[2].0.clone(), fraction: cards[2].1 },
        ],
    }
}

unsafe fn hide(hwnd: HWND, s: &mut ShellState) {
    s.visible = false;
    s.query.clear();
    s.selected = 0;
    let _ = ShowWindow(hwnd, SW_HIDE);
}

unsafe fn launch_selected(hwnd: HWND, s: &mut ShellState) {
    let target = aether_launcher::fuzzy_rank(&s.query, &s.apps).get(s.selected).map(|a| (*a).clone());
    if let Some(app) = target {
        match aether_launcher::launch(&app) {
            Ok(()) => hide(hwnd, s),
            Err(e) => tracing::error!("launch failed for {}: {e}", app.name),
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_HOTKEY if wp.0 as i32 == HOTKEY_LAUNCHER => {
                if let Some(s) = state_mut(hwnd) {
                    if s.visible {
                        hide(hwnd, s);
                    } else {
                        s.visible = true;
                        // Capture before showing so the backdrop never contains AETHER.
                        if let Err(e) = s.renderer.capture_backdrop() {
                            tracing::warn!("capture: {e}");
                        }
                        s.last_capture = Instant::now();
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = SetForegroundWindow(hwnd);
                        let _ = SetFocus(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_ACTIVATE => {
                // Clicking elsewhere dismisses the launcher, like Raycast/Spotlight.
                if (wp.0 & 0xffff) == 0 {
                    if let Some(s) = state_mut(hwnd) {
                        if s.visible {
                            hide(hwnd, s);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_CHAR => {
                if let Some(s) = state_mut(hwnd) {
                    if let Some(c) = char::from_u32(wp.0 as u32) {
                        if !c.is_control() {
                            s.query.push(c);
                            s.selected = 0;
                        }
                    }
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                if let Some(s) = state_mut(hwnd) {
                    let key = wp.0 as u16;
                    if key == VK_BACK.0 {
                        s.query.pop();
                        s.selected = 0;
                    } else if key == VK_DOWN.0 {
                        let n = result_count(s);
                        if n > 0 {
                            s.selected = (s.selected + 1).min(n - 1);
                        }
                    } else if key == VK_UP.0 {
                        s.selected = s.selected.saturating_sub(1);
                    } else if key == VK_RETURN.0 {
                        launch_selected(hwnd, s);
                    } else if key == VK_ESCAPE.0 {
                        hide(hwnd, s);
                    }
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if let Some(s) = state_mut(hwnd) {
                    if s.visible {
                        if s.last_capture.elapsed() > Duration::from_millis(250) {
                            if let Err(e) = s.renderer.capture_backdrop() {
                                tracing::warn!("capture: {e}");
                            }
                            s.last_capture = Instant::now();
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
