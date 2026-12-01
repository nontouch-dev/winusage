//! Registry-backed bits: "Start with Windows" and the taskbar colour mode.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ, RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::core::{HSTRING, PCWSTR, w};

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_VALUE: PCWSTR = w!("WinUsage");
/// Startup entry names used by earlier builds, before the renames to
/// OpenUsage and then WinUsage.
const LEGACY_RUN_VALUES: [PCWSTR; 2] = [w!("OpenUsage"), w!("ClaudeTaskbarUsage")];

/// True when the taskbar uses the light theme (`SystemUsesLightTheme = 1`).
pub fn taskbar_is_light() -> bool {
    let mut data: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: valid key/value names and an out buffer of the declared size.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    status == ERROR_SUCCESS && data == 1
}

fn exe_command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", exe.display()))
}

fn read_run_value(name: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let mut kind = REG_VALUE_TYPE::default();
    // SAFETY: out buffer and size match; strings are static literals.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            name,
            RRF_RT_REG_SZ,
            Some(&mut kind),
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// Startup entry exists and points at this executable.
pub fn start_with_windows() -> bool {
    match (read_run_value(RUN_VALUE), exe_command()) {
        (Some(value), Some(cmd)) => value.trim().eq_ignore_ascii_case(&cmd),
        _ => false,
    }
}

pub fn set_start_with_windows(enable: bool) {
    // SAFETY: the opened key is closed before returning; data pointers are
    // valid for the duration of each call.
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_READ | KEY_SET_VALUE, &mut key)
            != ERROR_SUCCESS
        {
            return;
        }
        if enable {
            if let Some(cmd) = exe_command() {
                let wide = HSTRING::from(cmd);
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr().cast::<u8>(),
                    (wide.len() + 1) * 2,
                );
                let _ = RegSetValueExW(key, RUN_VALUE, None, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(key, RUN_VALUE);
        }
        let _ = RegCloseKey(key);
    }
}

/// Open an https:// page in the default browser (other schemes are ignored).
pub fn open_url(url: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    if !url.starts_with("https://") {
        return;
    }
    // SAFETY: all strings outlive the call; no parent window is needed.
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Windows 11 rounded corners and a thin border colour for a borderless
/// window (the settings window). Ignored on older Windows.
pub fn round_window_corners(hwnd: windows::Win32::Foundation::HWND, [r, g, b]: [u8; 3]) {
    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    let corner = DWMWCP_ROUND;
    // COLORREF is 0x00BBGGRR.
    let border: u32 = u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16);
    // SAFETY: both attributes take a pointer to a 4-byte value of the size passed.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            size_of_val(&corner) as u32,
        );
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&raw const border).cast(), 4);
    }
}

/// A pre-rename Run value is taken over only when the exe it starts is gone
/// (an old build that was deleted). One whose exe exists may belong to
/// another app: openusage.ai's own OpenUsage uses the same name.
pub fn should_migrate_legacy(value: Option<&str>, exists: impl Fn(&Path) -> bool) -> bool {
    needs_repair(value, exists)
}

/// Replace dangling pre-rename "Start with Windows" entries with the WinUsage
/// one, so the user's choice carries over to this build.
pub fn migrate_legacy_startup() {
    let found: Vec<PCWSTR> = LEGACY_RUN_VALUES
        .into_iter()
        .filter(|&name| should_migrate_legacy(read_run_value(name).as_deref(), Path::exists))
        .collect();
    if found.is_empty() {
        return;
    }
    // SAFETY: the opened key is closed before returning.
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_SET_VALUE, &mut key) == ERROR_SUCCESS {
            for name in found {
                let _ = RegDeleteValueW(key, name);
            }
            let _ = RegCloseKey(key);
        }
    }
    set_start_with_windows(true);
}

/// Delete WinUsage's "Start with Windows" entry. Pre-rename names are left
/// alone: "OpenUsage" may belong to openusage.ai's app. True when removed.
pub fn remove_startup_entry() -> bool {
    if read_run_value(RUN_VALUE).is_none() {
        return false;
    }
    // SAFETY: the opened key is closed before returning.
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_SET_VALUE, &mut key) != ERROR_SUCCESS {
            return false;
        }
        let removed = RegDeleteValueW(key, RUN_VALUE) == ERROR_SUCCESS;
        let _ = RegCloseKey(key);
        removed
    }
}

/// The exe a Run value starts: the quoted path, or the whole value when it is
/// not quoted.
pub fn run_value_exe(value: &str) -> Option<PathBuf> {
    let value = value.trim();
    let path = match value.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest),
        None => value,
    };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// True when the Run value exists but its exe is gone (a WinGet upgrade
/// from 0.1.0 removes the versioned folder the value points into). A value
/// that starts another existing copy is left alone.
pub fn needs_repair(value: Option<&str>, exists: impl Fn(&Path) -> bool) -> bool {
    value.and_then(run_value_exe).is_some_and(|exe| !exists(&exe))
}

/// Point a dangling "Start with Windows" entry at this exe.
pub fn repair_startup() {
    if needs_repair(read_run_value(RUN_VALUE).as_deref(), Path::exists) {
        set_start_with_windows(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_another_apps_openusage_entry_alone() {
        // openusage.ai's own app may use the Run value name "OpenUsage".
        let value = Some(r#""C:\Users\a\AppData\Local\Programs\OpenUsage\OpenUsage.exe""#);
        assert!(!should_migrate_legacy(value, |_| true));
        assert!(should_migrate_legacy(value, |_| false));
        assert!(!should_migrate_legacy(None, |_| false));
    }

    #[test]
    fn repairs_only_a_dangling_entry() {
        let gone = |_: &Path| false;
        let there = |_: &Path| true;
        assert!(needs_repair(Some(r#""C:\WinGet\WinUsage-0.1.0\winusage.exe""#), gone));
        assert!(!needs_repair(Some(r#""C:\Tools\winusage.exe""#), there));
        assert!(!needs_repair(None, gone));
        assert!(!needs_repair(Some("  "), gone));
        assert_eq!(run_value_exe(r"C:\Tools\winusage.exe").unwrap(), PathBuf::from(r"C:\Tools\winusage.exe"));
    }
}
