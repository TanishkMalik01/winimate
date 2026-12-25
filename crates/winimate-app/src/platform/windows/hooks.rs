use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use std::thread;

use winimate_core::Phase;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetClassNameW, GetMessageW, GetWindowLongPtrW, GetWindowThreadProcessId,
    IsWindowVisible, TranslateMessage, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_SHOW,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND,
    EVENT_SYSTEM_MOVESIZESTART, GWL_EXSTYLE, GWL_STYLE, MSG, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

use super::capture::get_window_rect;
use crate::platform::{EventKind, WindowEvent};

static EVENT_TX: OnceLock<Sender<WindowEvent>> = OnceLock::new();

pub fn spawn_hook_thread(tx: Sender<WindowEvent>) {
    let _ = EVENT_TX.set(tx);
    thread::Builder::new()
        .name("winimate-winevent-hook".into())
        .spawn(|| unsafe {
            let h1 = SetWinEventHook(
                EVENT_SYSTEM_MINIMIZESTART,
                EVENT_SYSTEM_MINIMIZEEND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let h2 = SetWinEventHook(
                EVENT_OBJECT_DESTROY,
                EVENT_OBJECT_HIDE,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let h3 = SetWinEventHook(
                EVENT_SYSTEM_MOVESIZESTART,
                EVENT_SYSTEM_MOVESIZEEND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            cleanup_hook(h1);
            cleanup_hook(h2);
            cleanup_hook(h3);
        })
        .expect("failed to spawn WinEventHook thread");
}

pub fn is_left_mouse_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 }
}

unsafe fn cleanup_hook(hook: HWINEVENTHOOK) {
    if !hook.is_invalid() {
        let _ = UnhookWinEvent(hook);
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != 0 || hwnd.0.is_null() {
        return;
    }

    let kind = match event {
        EVENT_OBJECT_SHOW => EventKind::Phase(Phase::Open),
        EVENT_OBJECT_HIDE | EVENT_OBJECT_DESTROY => EventKind::Phase(Phase::Close),
        EVENT_SYSTEM_MINIMIZESTART => EventKind::Phase(Phase::Minimize),
        EVENT_SYSTEM_MINIMIZEEND => EventKind::Phase(Phase::Restore),
        EVENT_SYSTEM_MOVESIZESTART => EventKind::MoveStart,
        EVENT_SYSTEM_MOVESIZEEND => EventKind::MoveEnd,
        _ => return,
    };

    if !is_eligible_top_level(hwnd, kind) {
        return;
    }

    let hwnd_raw = hwnd.0 as isize;
    let rect = get_window_rect(hwnd_raw).unwrap_or_default();
    if !matches!(kind, EventKind::MoveEnd) && (rect.w < 80.0 || rect.h < 60.0) {
        return;
    }
    let exe_name = process_exe_name(hwnd).unwrap_or_default();
    if let Some(tx) = EVENT_TX.get() {
        let _ = tx.send(WindowEvent {
            hwnd: hwnd_raw,
            kind,
            rect,
            exe_name,
        });
    }
}

pub fn is_fullscreen_window(hwnd_raw: isize) -> bool {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let Some(rect) = get_window_rect(hwnd_raw) else {
        return false;
    };
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(mon, &mut info).as_bool() {
            return false;
        }
        let mw = (info.rcMonitor.right - info.rcMonitor.left) as f32;
        let mh = (info.rcMonitor.bottom - info.rcMonitor.top) as f32;
        (rect.w - mw).abs() <= 2.0 && (rect.h - mh).abs() <= 2.0
    }
}

fn is_ignored_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "SysShadow"
            | "#32768"
            | "tooltips_class32"
            | "IME"
            | "MSCTFIME UI"
            | "ThumbnailDeviceHelperWnd"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
            | "EdgeUiInputTopWndClass"
            | "Xaml_WindowedPopupClass"
            | "Ghost"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Windows.UI.Core.CoreWindow"
            | "Windows.UI.Composition.DesktopWindowContentBridge"
            | "ApplicationFrameInputSinkWindow"
            | "NotifyIconOverflowWindow"
    )
}

fn window_class_name(hwnd: HWND) -> Option<String> {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

fn is_eligible_top_level(hwnd: HWND, kind: EventKind) -> bool {
    if matches!(kind, EventKind::MoveEnd) {
        return true;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if (style & WS_CHILD.0) != 0 || (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }
        // Skip transparent/non-activating layered overlays, shadows, and popups.
        if (ex_style & WS_EX_LAYERED.0) != 0
            && (ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0)) != 0
        {
            return false;
        }
        if let Some(cls) = window_class_name(hwnd) {
            if is_ignored_class(&cls) {
                return false;
            }
        }
        if matches!(
            kind,
            EventKind::Phase(Phase::Open | Phase::Restore) | EventKind::MoveStart
        ) && !IsWindowVisible(hwnd).as_bool()
        {
            return false;
        }
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0
            && matches!(
                kind,
                EventKind::Phase(Phase::Open | Phase::Restore) | EventKind::MoveStart
            )
        {
            return false;
        }
        true
    }
}

pub fn process_exe_name(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
    }
}
