#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Native floating dock. It enumerates real top-level application windows,
//! draws their window icons, magnifies the hovered item, and restores/activates
//! the selected window. It is a separate process so dock failure cannot take
//! down the main launcher.

use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Mutex;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, Ellipse, EndPaint, FillRect, GetStockObject,
    InvalidateRect, RoundRect, SelectObject, SetBkMode, SetTextColor, TextOutW, HBRUSH, PAINTSTRUCT,
    PS_SOLID, TRANSPARENT, WHITE_BRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const ITEM: i32 = 56;
const PAD: i32 = 14;
const HEIGHT: i32 = 82;
const TIMER_REFRESH: usize = 1;
const TIMER_HOVER: usize = 2;

#[derive(Clone)]
struct WindowItem {
    hwnd: isize,
    title: String,
    icon: isize,
}

struct State {
    items: Vec<WindowItem>,
    hovered: Option<usize>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

fn hicon(raw: isize) -> HICON {
    HICON(raw as *mut c_void)
}

unsafe extern "system" fn collect(window: HWND, lparam: LPARAM) -> BOOL {
    if !IsWindowVisible(window).as_bool() {
        return BOOL(1);
    }
    if GetWindow(window, GW_OWNER).unwrap_or_default() != HWND::default() {
        return BOOL(1);
    }
    let length = GetWindowTextLengthW(window);
    if length <= 0 {
        return BOOL(1);
    }
    let mut text = vec![0u16; length as usize + 1];
    let copied = GetWindowTextW(window, &mut text);
    if copied <= 0 {
        return BOOL(1);
    }
    text.truncate(copied as usize);
    let title = String::from_utf16_lossy(&text);
    if title == "AETHER Dock" || title == "AETHER Notch" {
        return BOOL(1);
    }

    let mut icon_value: usize = 0;
    let _ = SendMessageTimeoutW(
        window,
        WM_GETICON,
        WPARAM(ICON_SMALL2 as usize),
        LPARAM(0),
        SMTO_ABORTIFHUNG,
        80,
        Some(&mut icon_value as *mut usize),
    );
    if icon_value == 0 {
        icon_value = GetClassLongPtrW(window, GCLP_HICONSM) as usize;
    }

    let items = &mut *(lparam.0 as *mut Vec<WindowItem>);
    items.push(WindowItem { hwnd: window.0 as isize, title, icon: icon_value as isize });
    BOOL(1)
}

unsafe fn enumerate() -> Vec<WindowItem> {
    let mut items = Vec::new();
    let _ = EnumWindows(Some(collect), LPARAM(&mut items as *mut _ as isize));
    items.truncate(12);
    items
}

unsafe fn position(window: HWND, count: usize) {
    let width = PAD * 2 + ITEM * count.max(1) as i32;
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let screen_h = GetSystemMetrics(SM_CYSCREEN);
    let _ = SetWindowPos(
        window,
        HWND_TOPMOST,
        (screen_w - width) / 2,
        screen_h - HEIGHT - 18,
        width,
        HEIGHT,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
}

fn hit_index(x: i32, count: usize) -> Option<usize> {
    if x < PAD {
        return None;
    }
    let index = ((x - PAD) / ITEM) as usize;
    (index < count).then_some(index)
}

unsafe fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(window, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(window, &mut client);
    let bg = CreateSolidBrush(COLORREF(0x00251b16));
    let border = CreatePen(PS_SOLID, 1, COLORREF(0x006d5b50));
    let old_brush = SelectObject(dc, bg);
    let old_pen = SelectObject(dc, border);
    let _ = RoundRect(dc, 0, 0, client.right, client.bottom, 26, 26);

    if let Ok(guard) = STATE.lock() {
        if let Some(state) = guard.as_ref() {
            for (i, item) in state.items.iter().enumerate() {
                let hover = state.hovered == Some(i);
                let size = if hover { 48 } else { 40 };
                let x = PAD + i as i32 * ITEM + (ITEM - size) / 2;
                let y = if hover { 8 } else { 14 };
                let icon = hicon(item.icon);
                if !icon.is_invalid() {
                    let _ = DrawIconEx(dc, x, y, icon, size, size, 0, HBRUSH::default(), DI_NORMAL);
                } else {
                    let tile = CreateSolidBrush(COLORREF(0x00e8984a));
                    let old = SelectObject(dc, tile);
                    let _ = Ellipse(dc, x, y, x + size, y + size);
                    SelectObject(dc, old);
                    let _ = DeleteObject(tile);
                }
                let indicator = CreateSolidBrush(COLORREF(0x00ffbf73));
                let r = RECT { left: x + size / 2 - 3, top: 68, right: x + size / 2 + 3, bottom: 72 };
                FillRect(dc, &r, indicator);
                let _ = DeleteObject(indicator);
                if hover {
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, COLORREF(0x00ffffff));
                    let label_text: String = item.title.chars().take(24).collect();
                    let label: Vec<u16> = label_text.encode_utf16().collect();
                    let _ = TextOutW(dc, x.max(4), 52, &label);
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

unsafe fn activate(item: &WindowItem) {
    let window = hwnd(item.hwnd);
    if IsIconic(window).as_bool() {
        let _ = ShowWindow(window, SW_RESTORE);
    } else {
        let _ = ShowWindow(window, SW_SHOW);
    }
    let _ = SetForegroundWindow(window);
}

unsafe fn refresh_items(window: HWND) {
    let self_raw = window.0 as isize;
    let mut items = enumerate();
    items.retain(|item| item.hwnd != self_raw);
    let count = items.len();
    if let Ok(mut guard) = STATE.lock() {
        if let Some(state) = guard.as_mut() {
            state.items = items;
            if state.hovered.is_some_and(|i| i >= count) {
                state.hovered = None;
            }
        }
    }
    position(window, count);
    let _ = InvalidateRect(window, None, false);
}

unsafe fn update_hover(window: HWND) {
    let mut point = POINT::default();
    if GetCursorPos(&mut point).is_err() {
        return;
    }
    let mut rect = RECT::default();
    if GetWindowRect(window, &mut rect).is_err() {
        return;
    }
    let inside = point.x >= rect.left && point.x <= rect.right && point.y >= rect.top && point.y <= rect.bottom;
    if !inside {
        let mut changed = false;
        if let Ok(mut guard) = STATE.lock() {
            if let Some(state) = guard.as_mut() {
                changed = state.hovered.take().is_some();
            }
        }
        if changed {
            let _ = InvalidateRect(window, None, false);
        }
    }
}

extern "system" fn wndproc(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                if let Ok(mut guard) = STATE.lock() {
                    *guard = Some(State { items: Vec::new(), hovered: None });
                }
                refresh_items(window);
                SetTimer(window, TIMER_REFRESH, 1500, None);
                SetTimer(window, TIMER_HOVER, 100, None);
                LRESULT(0)
            }
            WM_TIMER => {
                if wp.0 == TIMER_REFRESH {
                    refresh_items(window);
                } else {
                    update_hover(window);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let x = (lp.0 as u32 & 0xffff) as i16 as i32;
                let mut invalidate = false;
                if let Ok(mut guard) = STATE.lock() {
                    if let Some(state) = guard.as_mut() {
                        let next = hit_index(x, state.items.len());
                        invalidate = next != state.hovered;
                        state.hovered = next;
                    }
                }
                if invalidate {
                    let _ = InvalidateRect(window, None, false);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let x = (lp.0 as u32 & 0xffff) as i16 as i32;
                let target = STATE.lock().ok().and_then(|guard| {
                    guard.as_ref().and_then(|state| {
                        hit_index(x, state.items.len()).map(|index| state.items[index].clone())
                    })
                });
                if let Some(item) = target {
                    activate(&item);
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
            lpszClassName: w!("AetherFloatingDock"),
            hCursor: LoadCursorW(HINSTANCE::default(), IDC_HAND).unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let window = match CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.lpszClassName,
            w!("AETHER Dock"),
            WS_POPUP,
            0,
            0,
            600,
            HEIGHT,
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
