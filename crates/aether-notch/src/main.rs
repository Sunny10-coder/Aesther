#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! AETHER-Notch.exe: Dynamic Top Notch. A top-centre pill that morphs with a
//! spring between states driven by real activity: the current media session
//! (title, artist, play state), battery (percent, charging, low) and the clock.
//! Hovering expands it; clicking the media area toggles play/pause.

use aether_notch::{resolve_state, target_height, target_width, Activity, Spring, State};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Mutex;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetStockObject,
    RoundRect, SelectObject, SetBkMode, SetTextColor, TextOutW, HBRUSH, PAINTSTRUCT, PS_SOLID,
    TRANSPARENT, WHITE_BRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::GetSystemPowerStatus;
use windows::Win32::System::Power::SYSTEM_POWER_STATUS;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::*;

const TIMER_FRAME: usize = 1;
const TIMER_ACTIVITY: usize = 2;

struct NotchState {
    activity: Activity,
    state: State,
    width: Spring,
    height: Spring,
    hovered: bool,
    last: Instant,
}

static STATE: Mutex<Option<NotchState>> = Mutex::new(None);

fn read_battery(activity: &mut Activity) {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_ok() {
        activity.battery_percent = (status.BatteryLifePercent != 255).then_some(status.BatteryLifePercent);
        activity.battery_charging = status.ACLineStatus == 1 && status.BatteryLifePercent != 255;
        activity.battery_low = activity.battery_percent.is_some_and(|p| p <= 15);
    } else {
        activity.battery_percent = None;
        activity.battery_charging = false;
        activity.battery_low = false;
    }
}

fn read_media(activity: &mut Activity) {
    activity.media_title = None;
    activity.media_artist = None;
    activity.media_playing = false;
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else { return };
    let Ok(manager) = op.get() else { return };
    let Ok(session) = manager.GetCurrentSession() else { return };
    if let Ok(info) = session.GetPlaybackInfo() {
        if let Ok(status) = info.PlaybackStatus() {
            activity.media_playing =
                status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        }
    }
    let Ok(props_op) = session.TryGetMediaPropertiesAsync() else { return };
    let Ok(props) = props_op.get() else { return };
    if let Ok(title) = props.Title() {
        let t = title.to_string();
        if !t.is_empty() {
            activity.media_title = Some(t);
        }
    }
    if let Ok(artist) = props.Artist() {
        let a = artist.to_string();
        if !a.is_empty() {
            activity.media_artist = Some(a);
        }
    }
}

fn toggle_media() {
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else { return };
    let Ok(manager) = op.get() else { return };
    let Ok(session) = manager.GetCurrentSession() else { return };
    if let Ok(op) = session.TryTogglePlayPauseAsync() {
        let _ = op.get();
    }
}

fn clock_text() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

unsafe fn layout(window: HWND, width: f32, height: f32) {
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let w = width.round() as i32;
    let h = height.round() as i32;
    let _ = SetWindowPos(window, HWND_TOPMOST, (screen_w - w) / 2, 0, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

unsafe fn draw_text(dc: windows::Win32::Graphics::Gdi::HDC, x: i32, y: i32, text: &str, color: u32) {
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF(color));
    let wide: Vec<u16> = text.encode_utf16().collect();
    TextOutW(dc, x, y, &wide);
}

unsafe fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(window, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(window, &mut client);

    let bg = CreateSolidBrush(COLORREF(0x00140f0c));
    let border = CreatePen(PS_SOLID, 1, COLORREF(0x005a4a40));
    let old_brush = SelectObject(dc, bg);
    let old_pen = SelectObject(dc, border);
    let radius = client.bottom.min(36);
    RoundRect(dc, 0, -radius, client.right, client.bottom, radius, radius);

    if let Ok(guard) = STATE.lock() {
        if let Some(s) = guard.as_ref() {
            let white = 0x00f4f0ea;
            let muted = 0x00a89c90;
            let accent = 0x0073bfff;
            let warn = 0x004a6cff;
            let clock = clock_text();
            let w = client.right;
            match s.state {
                State::Idle => {
                    draw_text(dc, w / 2 - 20, 8, &clock, white);
                }
                State::Compact => {
                    let pct = s.activity.battery_percent.map(|p| format!("{p}%")).unwrap_or_default();
                    draw_text(dc, 16, 13, &clock, white);
                    draw_text(dc, w - 90, 13, &format!("\u{26A1} {pct}"), accent);
                }
                State::Media | State::DualActivity => {
                    let title = s.activity.media_title.clone().unwrap_or_default();
                    let title: String = title.chars().take(28).collect();
                    let glyph = if s.activity.media_playing { "\u{25B6}" } else { "\u{23F8}" };
                    draw_text(dc, 16, 13, glyph, accent);
                    draw_text(dc, 40, 13, &title, white);
                    if s.state == State::DualActivity {
                        let pct = s.activity.battery_percent.map(|p| format!("{p}%")).unwrap_or_default();
                        draw_text(dc, w - 70, 13, &format!("\u{26A1}{pct}"), accent);
                    } else {
                        draw_text(dc, w - 54, 13, &clock, muted);
                    }
                }
                State::Warning => {
                    let pct = s.activity.battery_percent.map(|p| format!("{p}%")).unwrap_or_default();
                    draw_text(dc, 16, 13, &format!("Low battery {pct}"), warn);
                    draw_text(dc, w - 54, 13, &clock, muted);
                }
                State::Expanded => {
                    draw_text(dc, 20, 14, &clock, white);
                    match (&s.activity.media_title, &s.activity.media_artist) {
                        (Some(t), artist) => {
                            let glyph = if s.activity.media_playing { "\u{25B6} Playing" } else { "\u{23F8} Paused" };
                            draw_text(dc, 20, 44, glyph, accent);
                            let t: String = t.chars().take(40).collect();
                            draw_text(dc, 20, 68, &t, white);
                            if let Some(a) = artist {
                                let a: String = a.chars().take(40).collect();
                                draw_text(dc, 20, 90, &a, muted);
                            }
                            draw_text(dc, 20, 118, "Click to play / pause", muted);
                        }
                        (None, _) => {
                            draw_text(dc, 20, 44, "No media session", muted);
                        }
                    }
                    match s.activity.battery_percent {
                        Some(p) => {
                            let label = if s.activity.battery_charging { format!("Charging {p}%") } else { format!("Battery {p}%") };
                            draw_text(dc, w - 150, 14, &label, if s.activity.battery_low { warn } else { accent });
                            let bar = RECT { left: w - 150, top: 40, right: w - 20, bottom: 48 };
                            let track = CreateSolidBrush(COLORREF(0x00332a24));
                            FillRect(dc, &bar, track);
                            let _ = DeleteObject(track);
                            let fill = RECT { left: w - 150, top: 40, right: w - 150 + (130 * p as i32) / 100, bottom: 48 };
                            let fb = CreateSolidBrush(COLORREF(if s.activity.battery_low { warn } else { accent }));
                            FillRect(dc, &fill, fb);
                            let _ = DeleteObject(fb);
                        }
                        None => draw_text(dc, w - 150, 14, "No battery", muted),
                    }
                }
                _ => {
                    draw_text(dc, 16, 13, &clock, white);
                }
            }
        }
    }

    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    let _ = DeleteObject(border);
    let _ = DeleteObject(bg);
    let _ = EndPaint(window, &ps);
}

unsafe fn hover_inside(window: HWND) -> bool {
    let mut p = POINT::default();
    if GetCursorPos(&mut p).is_err() {
        return false;
    }
    let mut r = RECT::default();
    if GetWindowRect(window, &mut r).is_err() {
        return false;
    }
    p.x >= r.left && p.x <= r.right && p.y >= r.top && p.y <= r.bottom
}

unsafe fn frame(window: HWND) {
    let mut apply: Option<(f32, f32)> = None;
    if let Ok(mut guard) = STATE.lock() {
        if let Some(s) = guard.as_mut() {
            let now = Instant::now();
            let dt = now.duration_since(s.last).as_secs_f32();
            s.last = now;
            let hovered = hover_inside(window);
            s.hovered = hovered;
            s.state = resolve_state(&s.activity, hovered);
            let tw = target_width(s.state);
            let th = target_height(s.state);
            if !(s.width.settled(tw) && s.height.settled(th)) {
                s.width.step(tw, dt);
                s.height.step(th, dt);
                apply = Some((s.width.value, s.height.value));
            }
        }
    }
    if let Some((w, h)) = apply {
        layout(window, w, h);
        let _ = InvalidateRect(window, None, false);
    }
}

unsafe fn poll_activity(window: HWND) {
    let mut activity = Activity::default();
    read_battery(&mut activity);
    read_media(&mut activity);
    let mut changed = false;
    if let Ok(mut guard) = STATE.lock() {
        if let Some(s) = guard.as_mut() {
            changed = s.activity != activity;
            s.activity = activity;
        }
    }
    let _ = changed;
    let _ = InvalidateRect(window, None, false);
}

extern "system" fn wndproc(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                *STATE.lock().unwrap() = Some(NotchState {
                    activity: Activity::default(),
                    state: State::Idle,
                    width: Spring::new(target_width(State::Idle), 18.0),
                    height: Spring::new(target_height(State::Idle), 18.0),
                    hovered: false,
                    last: Instant::now(),
                });
                layout(window, target_width(State::Idle), target_height(State::Idle));
                poll_activity(window);
                SetTimer(window, TIMER_FRAME, 8, None);
                SetTimer(window, TIMER_ACTIVITY, 1000, None);
                LRESULT(0)
            }
            WM_TIMER => {
                if wp.0 == TIMER_FRAME {
                    frame(window);
                } else {
                    poll_activity(window);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let has_media = STATE.lock().ok().and_then(|g| g.as_ref().map(|s| s.activity.media_title.is_some())).unwrap_or(false);
                if has_media {
                    toggle_media();
                    poll_activity(window);
                }
                LRESULT(0)
            }
            WM_PAINT => {
                paint(window);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(window, msg, wp, lp),
        }
    }
}

fn main() {
    unsafe {
        let module = match GetModuleHandleW(PCWSTR::null()) {
            Ok(m) => m,
            Err(_) => return,
        };
        let instance: HINSTANCE = module.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: w!("AetherDynamicNotch"),
            hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let window = match CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.lpszClassName,
            w!("AETHER Notch"),
            WS_POPUP,
            0,
            0,
            180,
            34,
            HWND::default(),
            HMENU::default(),
            instance,
            None,
        ) {
            Ok(w) => w,
            Err(_) => return,
        };
        let backdrop: i32 = 2;
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const c_void,
            size_of::<i32>() as u32,
        );
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
