//! aether-launcher: app discovery, fuzzy ranking, launching.
//! providers module adds calculator, file and command results.

pub mod providers;

use std::path::{Path, PathBuf};

pub use providers::{ProviderSet, ResultKind};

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

fn score(q: &str, text: &str) -> Option<i32> {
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
    wanted.is_none().then_some(result)
}

pub fn launch(app: &AppEntry) -> aether_core::Result<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = HSTRING::from(app.target.as_os_str());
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

/// Extract the first icon index from a shortcut (or EXE) as raw 32x32 BGRA
/// pixels using SHGetFileInfoW. Returns None if extraction fails (e.g. the
/// target file has no embedded icon or the runner has no shell available).
///
/// The caller (renderer) converts this to a D2D bitmap tile.
pub fn extract_icon_bgra(target: &Path) -> Option<Vec<u8>> {
    use std::mem::size_of;
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON};
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, DrawIconEx, GetIconInfo, DI_NORMAL, ICONINFO,
    };
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::Foundation::HWND;
    use windows::core::PCWSTR;

    let wide: Vec<u16> = target.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut info = SHFILEINFOW::default();
    let flags = SHGFI_ICON | SHGFI_SMALLICON;
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if ok == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let hicon = info.hIcon;
    const SZ: i32 = 32;
    let mut bgra = vec![0u8; (SZ * SZ * 4) as usize];
    unsafe {
        let hdc = CreateCompatibleDC(None);
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SZ,
                biHeight: -SZ,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut::<std::ffi::c_void>();
        let hbm = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let old = SelectObject(hdc, hbm);
        DrawIconEx(hdc, 0, 0, hicon, SZ, SZ, 0, None, DI_NORMAL).ok();
        std::ptr::copy_nonoverlapping(bits as *const u8, bgra.as_mut_ptr(), bgra.len());
        SelectObject(hdc, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc);
        let _ = DestroyIcon(hicon);
    }
    Some(bgra)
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
    fn dedup_case_insensitive() {
        let mut apps = vec![
            AppEntry { name: "Notepad".into(), target: "a.lnk".into() },
            AppEntry { name: "notepad".into(), target: "b.lnk".into() },
        ];
        apps.sort_by_key(|a| a.name.to_lowercase());
        apps.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
        assert_eq!(apps.len(), 1);
    }
}
