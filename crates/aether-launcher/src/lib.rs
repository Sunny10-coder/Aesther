//! aether-launcher: app discovery, fuzzy ranking, launching, shell icons.
//! The providers module adds calculator, file and command results.

pub mod providers;

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub use providers::{LaunchResult, ProviderSet, ResultKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    pub name: String,
    pub target: PathBuf,
}

pub fn discover_apps() -> Vec<AppEntry> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(v) = std::env::var("ProgramData") {
        roots.push(PathBuf::from(v).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(v) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(v).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    let mut out = Vec::new();
    for root in roots {
        walk(&root, &mut out);
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    out
}

fn walk(path: &Path, out: &mut Vec<AppEntry>) {
    let Ok(entries) = std::fs::read_dir(path) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            if let Some(name) = p.file_stem().and_then(|x| x.to_str()) {
                out.push(AppEntry { name: name.into(), target: p });
            }
        }
    }
}

pub fn fuzzy_rank<'a>(query: &str, apps: &'a [AppEntry]) -> Vec<&'a AppEntry> {
    let q = query.to_lowercase();
    let mut scored: Vec<_> = apps
        .iter()
        .filter_map(|a| score(&q, &a.name.to_lowercase()).map(|s| (s, a)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|x| x.1).collect()
}

/// Subsequence score with streak bonus and a prefix bonus. None = no match.
pub fn score(q: &str, text: &str) -> Option<i32> {
    if q.is_empty() {
        return Some(0);
    }
    let mut chars = q.chars();
    let mut wanted = chars.next();
    let (mut result, mut streak) = (0, 0);
    for c in text.chars() {
        if Some(c) == wanted {
            streak += 1;
            result += streak + 1;
            wanted = chars.next();
        } else {
            streak = 0;
        }
    }
    if wanted.is_some() {
        return None;
    }
    if text.starts_with(q) {
        result += 20;
    }
    Some(result)
}

/// Open a shortcut, executable, document or folder through the Windows shell.
pub fn open_path(target: &Path) -> aether_core::Result<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = HSTRING::from(target.as_os_str());
    let result = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(aether_core::AetherError::Windows(result.0 as u32))
    }
}

pub fn launch(app: &AppEntry) -> aether_core::Result<()> {
    open_path(&app.target)
}

/// Icon edge length in pixels produced by `extract_icon_bgra`.
pub const ICON_SIZE: u32 = 32;

/// Extract the shell icon for a path as 32x32 premultiplied BGRA pixels via
/// SHGetFileInfoW + DrawIconEx. Returns None when the shell has no icon.
pub fn extract_icon_bgra(target: &Path) -> Option<Vec<u8>> {
    use std::mem::size_of;
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBRUSH, HDC,
    };
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL};

    let wide: Vec<u16> = target.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info as *mut SHFILEINFOW),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let size = ICON_SIZE as i32;
    let mut out = vec![0u8; (ICON_SIZE * ICON_SIZE * 4) as usize];
    let drawn = unsafe {
        let hdc = CreateCompatibleDC(HDC::default());
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut::<std::ffi::c_void>();
        let drawn = match CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(hbm) => {
                let old = SelectObject(hdc, hbm);
                let ok = DrawIconEx(hdc, 0, 0, info.hIcon, size, size, 0, HBRUSH::default(), DI_NORMAL)
                    .is_ok();
                if ok && !bits.is_null() {
                    std::ptr::copy_nonoverlapping(bits as *const u8, out.as_mut_ptr(), out.len());
                }
                SelectObject(hdc, old);
                let _ = DeleteObject(hbm);
                ok
            }
            Err(_) => false,
        };
        let _ = DeleteDC(hdc);
        let _ = DestroyIcon(info.hIcon);
        drawn
    };
    if !drawn {
        return None;
    }
    normalize_icon_alpha(&mut out);
    Some(out)
}

/// Legacy icons drawn into a 32-bit DIB have zero alpha everywhere. Treat any
/// non-black pixel as opaque in that case; otherwise premultiply colour.
pub fn normalize_icon_alpha(px: &mut [u8]) {
    let has_alpha = px.chunks_exact(4).any(|p| p[3] != 0);
    for p in px.chunks_exact_mut(4) {
        if has_alpha {
            let a = p[3] as u32;
            p[0] = ((p[0] as u32 * a) / 255) as u8;
            p[1] = ((p[1] as u32 * a) / 255) as u8;
            p[2] = ((p[2] as u32 * a) / 255) as u8;
        } else if p[0] != 0 || p[1] != 0 || p[2] != 0 {
            p[3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks() {
        let a = vec![AppEntry { name: "Visual Studio Code".into(), target: "code.lnk".into() }];
        assert_eq!(fuzzy_rank("vsc", &a).len(), 1);
    }

    #[test]
    fn prefix_beats_scattered() {
        let a = vec![
            AppEntry { name: "Spotify Notes".into(), target: "a.lnk".into() },
            AppEntry { name: "Notepad".into(), target: "b.lnk".into() },
        ];
        assert_eq!(fuzzy_rank("note", &a)[0].name, "Notepad");
    }

    #[test]
    fn legacy_icon_alpha_made_opaque() {
        let mut px = vec![10, 20, 30, 0, 0, 0, 0, 0];
        normalize_icon_alpha(&mut px);
        assert_eq!(px[3], 255);
        assert_eq!(px[7], 0);
    }

    #[test]
    fn alpha_icon_premultiplied() {
        let mut px = vec![200, 200, 200, 128];
        normalize_icon_alpha(&mut px);
        assert_eq!(px[0], 100);
    }
}
