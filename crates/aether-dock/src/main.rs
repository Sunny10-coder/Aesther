#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Native floating dock. It enumerates real top-level application windows,
//! draws their live shell icons, magnifies the hovered item, and activates or
//! restores the selected window. It is deliberately a separate process so a
//! dock failure cannot take down the launcher.

use std::mem::size_of;
use std::sync::Mutex;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, Ellipse, EndPaint, FillRect, GetStockObject,
    RoundRect, SelectObject, SetBkMode, SetTextColor, TextOutW, HBRUSH, PAINTSTRUCT, PS_SOLID,
    TRANSPARENT, WHITE_BRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent;
use windows::Win32::UI::WindowsAndMessaging::*;

const ITEM: i32 = 56;
const PAD: i32 = 14;
const HEIGHT: i32 = 82;
const TIMER: usize = 1;

#[derive(Clone)]
struct WindowItem {
    hwnd: HWND,
    title: String,
    icon: HICON,
}

struct State {
    items: Vec<WindowItem>,
    hovered: Option<usize>,
    tracking: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if !IsWindowVisible(hwnd).as_bool() || GetWindow(hwnd, GW_OWNER).unwrap_or_default() != HWND::default() {
        return BOOL(1);
    }
    let length = GetWindowTextLengthW(hwnd);
    if length <= 0 {
        return BOOL(1);
    }
    let mut text = vec![0u16; length as usize + 1];
    let copied = GetWindowTextW(hwnd, &mut text);
    if copied <= 0 {
        return BOOL(1);
    }
    text.truncate(copied as usize);
    let title = String::from_utf16_lossy(&text);
    if title == "AETHER Dock" {
        return BOOL(1);
    }
    let mut icon = HICON::default();
    let result = SendMessageTimeoutW(
        hwnd,
        WM_GETICON,
        WPARAM(ICON_SMALL2 as usize),
        LPARAM(0),
        SMTO_ABORTIFHUNG,
        80,
        Some(&mut icon.0 as *mut _ as usize),
    );
    if result.0 == 0 || icon.is_invalid() {
        icon = HICON(GetClassLongPtrW(hwnd, GCLP_HICONSM));
    }
    let items = &mut *(lparam.0 as *mut Vec<WindowItem>);
    items.push(WindowItem { hwnd, title, icon });
    BOOL(1)
}

unsafe fn enumerate() -> Vec<WindowItem> {
    let mut items = Vec::new();
    let _ = EnumWindows(Some(collect), LPARAM(&mut items as *mut _ as isize));
    items.truncate(12);
    items
}

unsafe fn position(hwnd: HWND, count: usize) {
    let width = PAD * 2 + ITEM * count.max(1) as i32;
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let screen_h = GetSystemMetrics(SM_CYSCREEN);
    let _ = SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        (screen_w - width) / 2,
        screen_h - HEIGHT - 18,
        width,
        HEIGHT,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
}

unsafe fn hit_index(x: i32, count: usize) -> Option<usize> {
    let index = ((x - PAD) / ITEM) as usize;
    (x >= PAD && index < count).then_some(index)
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let bg = CreateSolidBrush(COLORREF(0x00251b16));
    let border = CreatePen(PS_SOLID, 1, COLORREF(0x006d5b50));
    let old_brush = SelectObject(dc, bg);
    let old_pen = SelectObject(dc, border);
    RoundRect(dc, 0, 0, client.right, client.bottom, 26, 26);

    if let Ok(guard) = STATE.lock() {
        if let Some(state) = guard.as_ref() {
            for (i, item) in state.items.iter().enumerate() {
                let hover = state.hovered == Some(i);
                let size = if hover { 48 } else { 40 };
                let x = PAD + i as i32 * ITEM + (ITEM - size) / 2;
                let y = if hover { 8 } else { 14 };
                if !item.icon.is_invalid() {
                    let _ = DrawIconEx(dc, x, y, item.icon, size, size, 0, HBRUSH::default(), DI_NORMAL);
                } else {
                    let tile = CreateSolidBrush(COLORREF(0x00e8984a));
                    let old = SelectObject(dc, tile);
                    Ellipse(dc, x, y, x + size, y + size);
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
                    let label: Vec<u16> = item.title.chars().take(24).collect::<String>().encode_utf16().collect();
                    TextOutW(dc, x.max(4), 52, &label);
                }
            }
        }
    }
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    let _ = DeleteObject(border);
    let _ = DeleteObject(bg);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn activate(item: &WindowItem) {
    if IsIconic(item.hwnd).as_bool() {
        let _ = ShowWindow(item.hwnd, SW_RESTORE);
    } else {
        let _ = ShowWindow(item.hwnd, SW_SHOW);
    }
    let _ = SetForegroundWindow(item.hwnd);
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let mut items = enumerate();
                items.retain(|item| item.hwnd != hwnd);
                position(hwnd, items.len());
                *STATE.lock().unwrap() = Some(State { items, hovered: None, tracking: false });
                SetTimer(hwnd, TIMER, 1500, None);
                LRESULT(0)
            }
            WM_TIMER => {
                let hovered = STATE.lock().ok().and_then(|g| g.as_ref().and_then(|s| s.hovered));
                if hovered.is_none() {
                    let mut items = enumerate();
                    items.retain(|item| item.hwnd != hwnd);
                    let count = items.len();
                    if let Ok(mut guard) = STATE.lock() {
                        if let Some(state) = guard.as_mut() { state.items = items; }
                    }
                    position(hwnd, count);
                    let _ = InvalidateRect(hwnd, None, false);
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
                        if !state.tracking {
                            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, ..Default::default() };
                            let _ = TrackMouseEvent(&mut track);
                            state.tracking = true;
                        }
                    }
                }
                if invalidate { let _ = InvalidateRect(hwnd, None, false); }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                if let Ok(mut guard) = STATE.lock() {
                    if let Some(state) = guard.as_mut() { state.hovered = None; state.tracking = false; }
                }
                let _ = InvalidateRect(hwnd, None, false);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let x = (lp.0 as u32 & 0xffff) as i16 as i32;
                if let Ok(guard) = STATE.lock() {
                    if let Some(state) = guard.as_ref() {
                        if let Some(index) = hit_index(x, state.items.len()) { activate(&state.items[index]); }
                    }
                }
                LRESULT(0)
            }
            WM_PAINT => { paint(hwnd); LRESULT(0) }
            WM_ERASEBKGND => LRESULT(1),
            WM_DESTROY => { PostQuitMessage(0); LRESULT(0) }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn main() {
    unsafe {
        let module = match GetModuleHandleW(PCWSTR::null()) { Ok(m) => m, Err(_) => return };
        let instance: HINSTANCE = module.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: w!("AetherFloatingDock"),
            hCursor: LoadCursorW(HINSTANCE::default(), IDC_HAND).unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 { return; }
        let hwnd = match CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.lpszClassName,
            w!("AETHER Dock"),
            WS_POPUP,
            0, 0, 600, HEIGHT,
            HWND::default(), HMENU::default(), instance, None,
        ) { Ok(h) => h, Err(_) => return };
        let backdrop: i32 = 2;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &backdrop as *const _ as _, size_of::<i32>() as u32);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
