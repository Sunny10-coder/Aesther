//! Captures and restores the desktop work area. This is an in-process RAII
//! guard; an independent helper process is still required for hard-crash
//! recovery and is not claimed complete.

use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPI_GETWORKAREA, SPI_SETWORKAREA,
};

pub struct WorkAreaGuard {
    original: RECT,
    restored: bool,
}

impl WorkAreaGuard {
    pub fn capture() -> windows::core::Result<Self> {
        let mut original = RECT::default();
        unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut original as *mut _ as *mut _),
                Default::default(),
            )?;
        }
        Ok(Self {
            original,
            restored: false,
        })
    }

    pub fn restore(&mut self) {
        if self.restored {
            return;
        }
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_SETWORKAREA,
                0,
                Some(&mut self.original as *mut _ as *mut _),
                SPIF_SENDCHANGE,
            );
        }
        self.restored = true;
    }
}

impl Drop for WorkAreaGuard {
    fn drop(&mut self) {
        self.restore();
    }
}
