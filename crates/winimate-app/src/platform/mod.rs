use std::path::PathBuf;

use winimate_core::{Phase, WindowRect};

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct WindowEvent {
    pub hwnd: isize,
    pub phase: Phase,
    pub rect: WindowRect,
    pub exe_name: String,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::run_daemon;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::run_daemon;

#[allow(dead_code)]
pub fn launch_settings_subprocess(config_path: &PathBuf) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe)
            .arg("--settings")
            .arg("--config")
            .arg(config_path)
            .spawn();
    }
}
