use std::time::Instant;

use winimate_core::{Snapshot, WindowRect};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

pub fn get_window_rect(hwnd_raw: isize) -> Option<WindowRect> {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect).ok()?;
        let w = (rect.right - rect.left) as f32;
        let h = (rect.bottom - rect.top) as f32;
        if w < 16.0 || h < 16.0 {
            return None;
        }
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        Some(WindowRect::new(rect.left as f32, rect.top as f32, w, h, scale))
    }
}

/// Captures a window into an RGBA8 snapshot using `PrintWindow(PW_RENDERFULLCONTENT)`.
/// Preserves genuine alpha channels (so invisible DWM shadow borders never turn solid black),
/// and rejects blank or unpainted single-color frames.
pub fn capture_window(hwnd_raw: isize) -> Option<Snapshot> {
    let rect = get_window_rect(hwnd_raw)?;
    let width = (rect.w.round() as i32).clamp(16, 4096);
    let height = (rect.h.round() as i32).clamp(16, 4096);
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
            return None;
        }
        let bmp = CreateCompatibleBitmap(screen_dc, width, height);
        if bmp.is_invalid() {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            return None;
        }

        let old_obj = SelectObject(mem_dc, bmp.into());
        let ok = PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT).as_bool();

        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let rows = if ok {
            GetDIBits(
                mem_dc,
                bmp,
                0,
                height as u32,
                Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(mem_dc, old_obj);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);

        if rows == 0 {
            return None;
        }

        // Convert BGRA -> RGBA. Only force alpha=255 when the ENTIRE frame has alpha==0
        // (legacy GDI output); otherwise preserve real alpha so transparent DWM borders
        // and rounded corners never turn into opaque black boxes!
        let mut has_any_alpha = false;
        for px in pixels.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            if px[3] != 0 {
                has_any_alpha = true;
            }
        }
        if !has_any_alpha {
            for px in pixels.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }

        let snap = Snapshot {
            width: width as u32,
            height: height as u32,
            pixels,
            rect,
            captured_at: Instant::now(),
        };
        if snap.is_usable() {
            Some(snap)
        } else {
            None
        }
    }
}
