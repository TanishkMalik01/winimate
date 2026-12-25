use std::collections::HashMap;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_ALPHA,
    WS_EX_LAYERED,
};

#[derive(Clone, Copy, Debug)]
struct SavedStyle {
    ex_style: isize,
}

/// Opt-in best-effort alpha hiding for non-elevated, non-already-layered windows.
/// Always restores every touched window on drop so no window can get stuck invisible.
pub struct WindowHider {
    saved: HashMap<isize, SavedStyle>,
}

impl WindowHider {
    pub fn new() -> Self {
        Self {
            saved: HashMap::new(),
        }
    }

    pub fn try_hide(&mut self, hwnd_raw: isize) -> bool {
        if self.saved.contains_key(&hwnd_raw) {
            return true;
        }
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        unsafe {
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if ex_style == 0 {
                return false;
            }
            // Never alter windows that already use WS_EX_LAYERED (avoids breaking custom transparency).
            if (ex_style as u32 & WS_EX_LAYERED.0) != 0 {
                return false;
            }
            let patched = ex_style | WS_EX_LAYERED.0 as isize;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, patched);
            if SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 0, LWA_ALPHA)
                .is_err()
            {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style);
                return false;
            }
            self.saved.insert(hwnd_raw, SavedStyle { ex_style });
            true
        }
    }

    pub fn restore(&mut self, hwnd_raw: isize) {
        let Some(prev) = self.saved.remove(&hwnd_raw) else {
            return;
        };
        Self::apply_restore(hwnd_raw, prev);
    }

    pub fn restore_all(&mut self) {
        let entries: Vec<(isize, SavedStyle)> = self.saved.drain().collect();
        for (hwnd_raw, prev) in entries {
            Self::apply_restore(hwnd_raw, prev);
        }
    }

    fn apply_restore(hwnd_raw: isize, prev: SavedStyle) {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        unsafe {
            let _ = SetLayeredWindowAttributes(
                hwnd,
                windows::Win32::Foundation::COLORREF(0),
                255,
                LWA_ALPHA,
            );
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, prev.ex_style);
        }
    }
}

impl Drop for WindowHider {
    fn drop(&mut self) {
        self.restore_all();
    }
}
