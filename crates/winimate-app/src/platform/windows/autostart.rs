use windows::core::w;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};

const RUN_KEY_PATH: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE_NAME: windows::core::PCWSTR = w!("winimate");

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, Some(0), KEY_QUERY_VALUE, &mut hkey)
            .is_err()
        {
            return false;
        }
        let mut size: u32 = 0;
        let ok = RegQueryValueExW(hkey, VALUE_NAME, None, None, None, Some(&mut size)).is_ok()
            && size > 2;
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn set_autostart_enabled(enable: bool) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, Some(0), KEY_SET_VALUE, &mut hkey)
            .ok()
            .map_err(|e| format!("Failed to open HKCU Run key: {e}"))?;

        let result = if enable {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Failed to resolve executable path: {e}"))?;
            let cmd = format!("\"{}\" --background", exe.display());
            let wide: Vec<u16> = cmd.encode_utf16().chain(Some(0)).collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            RegSetValueExW(hkey, VALUE_NAME, Some(0), REG_SZ, Some(bytes))
                .ok()
                .map_err(|e| format!("Failed to write startup entry: {e}"))
        } else {
            let status = RegDeleteValueW(hkey, VALUE_NAME);
            // Treat missing value (ERROR_FILE_NOT_FOUND = 2) as already disabled.
            if status.is_ok() || status.0 == 2 {
                Ok(())
            } else {
                Err(format!("Failed to remove startup entry: {:?}", status))
            }
        };
        let _ = RegCloseKey(hkey);
        result
    }
}
