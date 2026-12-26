use winimate_core::{Phase, WindowRect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EventKind {
    Phase(Phase),
    MoveStart,
    MoveEnd,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct WindowEvent {
    pub hwnd: isize,
    pub kind: EventKind,
    pub rect: WindowRect,
    pub exe_name: String,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{is_autostart_enabled, run_daemon, set_autostart_enabled};

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::{is_autostart_enabled, run_daemon, set_autostart_enabled};

#[allow(dead_code)]
pub fn launch_settings_subprocess(config_path: &std::path::Path) {
    match std::env::current_exe() {
        Ok(exe) => {
            if let Err(err) = std::process::Command::new(exe)
                .arg("--settings")
                .arg("--config")
                .arg(config_path)
                .spawn()
            {
                log::warn!("Failed to launch style picker subprocess: {err}");
            }
        }
        Err(err) => log::warn!("Failed to resolve current executable: {err}"),
    }
}
