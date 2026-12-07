#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! AETHER-TaskManager.exe: native graphical process monitor. It renders live
//! CPU, RAM, history and a process table. Double-clicking a process asks for
//! confirmation before ending it.

use aether_taskmanager::{ProcessInfo, TaskManager};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Mutex;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetStockObject,
    InvalidateRect, LineTo, MoveToEx, Rectangle, RoundRect, SelectObject, SetBkMode, SetTextColor,
    TextOutW, HBRUSH, HDC, PAINTSTRUCT, PS_SOLID, TRANSPARENT, WHITE_BRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const TIMER_REFRESH: usize = 1;
const TIMER_FRAME: usize = 2;
const ROW_H: i32 = 24;
const HEADER_H: i32 = 188;
const MAX_HISTORY: usize = 96;

struct UiState {
    tm: TaskManager,
    processes: Vec<ProcessInfo>,
    cpu_history: Vec<f32>,
    ram_history: Vec<f32>,
    selected: Option<usize>,
    scroll: usize,
    last_update: Instant,
}

static STATE: Mutex<Option<UiState>> = Mutex::new(None);

fn text(dc: HDC, x: i32, y: i32, s: &str, color: u32) {
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(color));
        let wide: Vec<u16> = s.encode_utf16().collect();
        let _ = TextOutW(dc, x, y, &wide);
    }
}

fn brush(color: u32) -> HBRUSH {
    unsafe { CreateSolidBrush(COLORREF(color)) }
}

unsafe fn graph(dc: HDC, rect: RECT, values: &[f32], max: f32, color: u32, label: &str) {
    let bg = brush(0x00201815);
    FillRect(dc, &rect, bg);
    let _ = DeleteObject(bg);
    let pen = CreatePen(PS_SOLID, 2, COLORREF(color));
    let old = SelectObject(dc, pen);
    if values.len() > 1 {
        for (i, v) in values.iter().enumerate() {
            let x = rect.left
                + (i as i32 * (rect.right - rect.left - 4)) / (values.len().max(2) as i32 - 1)
                + 2;
            let frac = (*v as f64 / max.max(1.0) as f64).clamp(0.0, 1.0);
            let y = rect.bottom - 4 - ((rect.bottom - rect.top - 8) as f64 * frac) as i32;
            if i == 0 {
                let _ = MoveToEx(dc, x, y, None);
            } else {
                let _ = LineTo(dc, x, y);
            }
        }
    }
    SelectObject(dc, old);
    let _ = DeleteObject(pen);
    text(dc, rect.left + 8, rect.top + 6, label, 0x00f4f0ea);
}

unsafe fn refresh() {
    if let Ok(mut guard) = STATE.lock() {
        if let Some(s) = guard.as_mut() {
            let cpu = s.tm.cpu_percent();
            let (used, total) = s.tm.memory();
            let ram = if total > 0 { used as f32 / total as f32 * 100.0 } else { 0.0 };
            s.cpu_history.push(cpu);
            s.ram_history.push(ram);
            if s.cpu_history.len() > MAX_HISTORY { s.cpu_history.remove(0); }
            if s.ram_history.len() > MAX_HISTORY { s.ram_history.remove(0); }
            s.processes = s.tm.snapshot();
            s.processes.sort_by(|a, b| {
                b.cpu_percent.partial_cmp(&a.cpu_percent).unwrap_or(std::cmp::Ordering::Equal)
            });
            s.last_update = Instant::now();
        }
    }
}

unsafe fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(window, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(window, &mut client);
    let bg = brush(0x00140f0c);
    FillRect(dc, &client, bg);
    let _ = DeleteObject(bg);

    if let Ok(guard) = STATE.lock() {
        if let Some(s) = guard.as_ref() {
            let card = brush(0x00251b16);
            let border = CreatePen(PS_SOLID, 1, COLORREF(0x006d5b50));
            let old_b = SelectObject(dc, card);
            let old_p = SelectObject(dc, border);
            let _ = RoundRect(dc, 14, 12, client.right - 14, 86, 22, 22);
            text(dc, 32, 28, "AETHER Task Manager", 0x00ffffff);
            let cpu = s.cpu_history.last().copied().unwrap_or_default();
            let ram = s.ram_history.last().copied().unwrap_or_default();
            text(
                dc,
                32,
                54,
                &format!("CPU {:>5.1}%     RAM {:>5.1}%     Processes {}", cpu, ram, s.processes.len()),
                0x00b8aea4,
            );
            graph(
                dc,
                RECT { left: 14, top: 96, right: client.right / 2 - 8, bottom: 176 },
                &s.cpu_history,
                100.0,
                0x0073bfff,
                "CPU history",
            );
            graph(
                dc,
                RECT { left: client.right / 2 + 8, top: 96, right: client.right - 14, bottom: 176 },
                &s.ram_history,
                100.0,
                0x00ffbf73,
                "RAM history",
            );

            let header = brush(0x00201815);
            FillRect(
                dc,
                &RECT { left: 14, top: HEADER_H, right: client.right - 14, bottom: HEADER_H + 28 },
                header,
            );
            let _ = DeleteObject(header);
            text(dc, 24, HEADER_H + 7, "PID", 0x00b8aea4);
            text(dc, 96, HEADER_H + 7, "Process", 0x00b8aea4);
            text(dc, client.right - 240, HEADER_H + 7, "CPU", 0x00b8aea4);
            text(dc, client.right - 150, HEADER_H + 7, "Memory", 0x00b8aea4);

            let visible_rows = ((client.bottom - HEADER_H - 36).max(1) / ROW_H) as usize;
            for (row, p) in s.processes.iter().skip(s.scroll).take(visible_rows).enumerate() {
                let y = HEADER_H + 28 + row as i32 * ROW_H;
                if s.selected == Some(s.scroll + row) {
                    let selected = brush(0x00412d1f);
                    FillRect(
                        dc,
                        &RECT { left: 14, top: y, right: client.right - 14, bottom: y + ROW_H },
                        selected,
                    );
                    let _ = DeleteObject(selected);
                }
                let name: String = p.name.chars().take(44).collect();
                text(dc, 24, y + 5, &p.pid.to_string(), 0x00d8d0c8);
                text(dc, 96, y + 5, &name, 0x00f4f0ea);
                text(dc, client.right - 240, y + 5, &format!("{:>5.1}%", p.cpu_percent), 0x0073bfff);
                text(
                    dc,
                    client.right - 150,
                    y + 5,
                    &format!("{:>6.1} MB", p.memory_bytes as f64 / 1024.0 / 1024.0),
                    0x00ffbf73,
                );
            }
            let _ = Rectangle(dc, 14, HEADER_H, client.right - 14, client.bottom - 14);
            text(
                dc,
                24,
                client.bottom - 36,
                "Double-click a row to end process after confirmation. Mouse wheel scrolls.",
                0x00a89c90,
            );
            SelectObject(dc, old_p);
            SelectObject(dc, old_b);
            let _ = DeleteObject(border);
            let _ = DeleteObject(card);
        }
    }
    let _ = EndPaint(window, &ps);
}

fn row_at(y: i32, scroll: usize, client_bottom: i32) -> Option<usize> {
    if y < HEADER_H + 28 || y > client_bottom - 14 { return None; }
    Some(scroll + ((y - HEADER_H - 28) / ROW_H) as usize)
}

unsafe fn confirm_end(window: HWND, index: usize) {
    let target = STATE
        .lock()
        .ok()
        .and_then(|g| g.as_ref().and_then(|s| s.processes.get(index).cloned()));
    let Some(p) = target else { return };
    let message = format!(
        "End process {} (PID {})?\n\nUnsaved work in this application may be lost.",
        p.name, p.pid
    );
    let wide: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    let result = MessageBoxW(
        window,
        PCWSTR(wide.as_ptr()),
        w!("Confirm end process"),
        MB_OKCANCEL | MB_ICONWARNING,
    );
    if result == IDOK {
        if let Ok(mut guard) = STATE.lock() {
            if let Some(s) = guard.as_mut() { let _ = s.tm.end_process(p.pid); }
        }
        refresh();
        let _ = InvalidateRect(window, None, false);
    }
}

extern "system" fn wndproc(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let mut tm = TaskManager::new();
                let processes = tm.snapshot();
                if let Ok(mut guard) = STATE.lock() {
                    *guard = Some(UiState {
                        tm,
                        processes,
                        cpu_history: Vec::new(),
                        ram_history: Vec::new(),
                        selected: None,
                        scroll: 0,
                        last_update: Instant::now(),
                    });
                }
                refresh();
                SetTimer(window, TIMER_REFRESH, 1000, None);
                SetTimer(window, TIMER_FRAME, 250, None);
                LRESULT(0)
            }
            WM_TIMER => {
                if wp.0 == TIMER_REFRESH { refresh(); }
                let _ = InvalidateRect(window, None, false);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xffff) as i16;
                if let Ok(mut guard) = STATE.lock() {
                    if let Some(s) = guard.as_mut() {
                        if delta < 0 {
                            s.scroll = (s.scroll + 3).min(s.processes.len().saturating_sub(1));
                        } else {
                            s.scroll = s.scroll.saturating_sub(3);
                        }
                    }
                }
                let _ = InvalidateRect(window, None, false);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let y = ((lp.0 as u32 >> 16) & 0xffff) as i16 as i32;
                let mut client = RECT::default();
                let _ = GetClientRect(window, &mut client);
                if let Ok(mut guard) = STATE.lock() {
                    if let Some(s) = guard.as_mut() {
                        if let Some(i) = row_at(y, s.scroll, client.bottom) {
                            if i < s.processes.len() { s.selected = Some(i); }
                        }
                    }
                }
                let _ = InvalidateRect(window, None, false);
                LRESULT(0)
            }
            WM_LBUTTONDBLCLK => {
                let y = ((lp.0 as u32 >> 16) & 0xffff) as i16 as i32;
                let mut client = RECT::default();
                let _ = GetClientRect(window, &mut client);
                let index = STATE
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().and_then(|s| row_at(y, s.scroll, client.bottom)));
                if let Some(i) = index { confirm_end(window, i); }
                LRESULT(0)
            }
            WM_PAINT => { paint(window); LRESULT(0) }
            WM_ERASEBKGND => LRESULT(1),
            WM_DESTROY => { PostQuitMessage(0); LRESULT(0) }
            _ => DefWindowProcW(window, msg, wp, lp),
        }
    }
}

fn main() {
    unsafe {
        let module = match GetModuleHandleW(PCWSTR::null()) { Ok(m) => m, Err(_) => return };
        let instance: HINSTANCE = module.into();
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: w!("AetherTaskManager"),
            hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 { return; }
        let window = match CreateWindowExW(
            WS_EX_APPWINDOW,
            class.lpszClassName,
            w!("AETHER Task Manager"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            940,
            680,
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
        let _ = ShowWindow(window, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
