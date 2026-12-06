#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! AETHER.exe native shell.
//!
//! Owns one frameless DirectComposition window rendered by `aether-renderer`
//! (runtime-compiled HLSL glass pass). Alt+Space toggles the window. Shell state
//! lives in GWLP_USERDATA; there is no `static mut`.

use aether_core::tokens::{GlassParams, GlassPreset};
use aether_core::AetherError;
use aether_renderer::Renderer;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindowLongPtrW,
    KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, ShowWindow, TranslateMessage, GWLP_USERDATA, HMENU, IDC_ARROW, MSG,
    SW_HIDE, SW_SHOW, WM_DESTROY, WM_HOTKEY, WM_NCDESTROY, WM_SIZE, WM_TIMER, WNDCLASSW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const HOTKEY_LAUNCHER: i32 = 1;
const FRAME_TIMER: usize = 1;
const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

struct ShellState {
    renderer: Renderer,
    params: GlassParams,
    started: Instant,
    apps: Vec<aether_launcher::AppEntry>,
    visible: bool,
}

fn win_err(e: windows::core::Error) -> AetherError {
    AetherError::Windows(e.code().0 as u32)
}

fn main() {
    tracing_subscriber::fmt().with_env_filter("info").init();
    let _work_area_guard = aether_watchdog::WorkAreaGuard::capture().ok();
    if let Err(e) = unsafe { run() } {
        tracing::error!("AETHER shell failed: {e}");
    }
}

unsafe fn run() -> aether_core::Result<()> {
    let module = GetModuleHandleW(PCWSTR::null()).map_err(win_err)?;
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
        return Err(win_err(windows::core::Error::from_win32()));
    }

    let hwnd = CreateWindowExW(
        WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST,
        class_name,
        w!("AETHER"),
        WS_POPUP | WS_VISIBLE,
        200,
        120,
        WIDTH as i32,
        HEIGHT as i32,
        HWND::default(),
        HMENU::default(),
        instance,
        None,
    )
    .map_err(win_err)?;

    let mut renderer = Renderer::new(hwnd, WIDTH, HEIGHT)?;
    let params = aether_glass::params_for(GlassPreset::LiquidGlass);
    renderer.render(params)?;

    let apps = aether_launcher::discover_apps();
    tracing::info!("indexed {} Start Menu applications", apps.len());

    let state = Box::new(ShellState {
        renderer,
        params,
        started: Instant::now(),
        apps,
        visible: true,
    });
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);

    if let Err(e) = RegisterHotKey(hwnd, HOTKEY_LAUNCHER, MOD_ALT | MOD_NOREPEAT, VK_SPACE.0 as u32) {
        tracing::warn!("Alt+Space could not be registered (in use by another app): {e}");
    }
    SetTimer(hwnd, FRAME_TIMER, 16, None);

    let mut message = MSG::default();
    while GetMessageW(&mut message, HWND::default(), 0, 0).as_bool() {
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    Ok(())
}

unsafe fn state_mut<'a>(hwnd: HWND) -> Option<&'a mut ShellState> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ShellState;
    ptr.as_mut()
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_HOTKEY if wp.0 as i32 == HOTKEY_LAUNCHER => {
                if let Some(s) = state_mut(hwnd) {
                    s.visible = !s.visible;
                    let _ = ShowWindow(hwnd, if s.visible { SW_SHOW } else { SW_HIDE });
                    if s.visible {
                        let _ = SetForegroundWindow(hwnd);
                        tracing::info!("launcher shown ({} apps available)", s.apps.len());
                    }
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if let Some(s) = state_mut(hwnd) {
                    if s.visible {
                        s.params.time = s.started.elapsed().as_secs_f32();
                        if let Err(e) = s.renderer.render(s.params) {
                            tracing::error!("render failed: {e}");
                        }
                    }
                }
                LRESULT(0)
            }
            WM_SIZE => {
                if let Some(s) = state_mut(hwnd) {
                    let width = (lp.0 as u32 & 0xffff).max(1);
                    let height = ((lp.0 as u32 >> 16) & 0xffff).max(1);
                    if let Err(e) = s.renderer.resize(width, height) {
                        tracing::error!("resize failed: {e}");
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
                let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut ShellState;
                if !ptr.is_null() {
                    drop(Box::from_raw(ptr));
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
