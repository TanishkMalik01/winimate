use std::path::PathBuf;

pub fn run_daemon(config_path: PathBuf, _open_picker: bool) -> Result<(), String> {
    Err(format!(
        "winimate background daemon requires Windows 10/11 (DWM/WinEventHook). \
         Use `winimate --settings --config {}` to preview the Style Picker UI on this platform.",
        config_path.display()
    ))
}

pub fn is_autostart_enabled() -> bool {
    false
}

pub fn set_autostart_enabled(_enable: bool) -> Result<(), String> {
    Err("Start with Windows is only available on Windows.".to_string())
}
