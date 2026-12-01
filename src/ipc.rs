//! Talking between the taskbar process and the settings window process.
//!
//! The settings window runs as `winusage.exe --settings` (egui
//! owns its own event loop, so it cannot share the widget's message loop).
//! It saves settings.json and then posts a registered window message to the
//! widget's hidden controller window.

use std::os::windows::process::CommandExt;

use windows::Win32::Foundation::{CloseHandle, LPARAM, WPARAM};
use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, FindWindowW, IsIconic, PostMessageW,
    RegisterWindowMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow, WM_CLOSE,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Window class of the widget process's hidden controller window.
pub const CONTROLLER_CLASS: PCWSTR = w!("WinUsage.Controller");
/// Title of the settings window (also used to find and focus it).
pub const SETTINGS_TITLE: &str = "WinUsage Settings";
/// Held by the running widget process (one per user session).
pub const INSTANCE_MUTEX: PCWSTR = w!("Local\\WinUsage.SingleInstance");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Notice {
    /// settings.json changed: reload it.
    SettingsChanged = 1,
    /// Fetch usage now.
    RefreshNow = 2,
    /// Run the WinGet update (the settings window is closing itself).
    StartUpdate = 3,
    /// Exit (`--cleanup`).
    Exit = 4,
}

impl Notice {
    pub fn from_wparam(value: usize) -> Option<Self> {
        match value {
            1 => Some(Self::SettingsChanged),
            2 => Some(Self::RefreshNow),
            3 => Some(Self::StartUpdate),
            4 => Some(Self::Exit),
            _ => None,
        }
    }
}

/// The registered message id both processes use for `Notice`s.
pub fn notice_message() -> u32 {
    // SAFETY: static NUL-terminated name.
    unsafe { RegisterWindowMessageW(w!("WinUsage.Notice")) }
}

/// Tell the running widget process about a change. Returns false (and does
/// nothing) when the widget is not running.
pub fn notify_widget(notice: Notice) -> bool {
    // SAFETY: FindWindowW/PostMessageW with valid arguments; a missing window
    // just makes them fail.
    unsafe {
        match FindWindowW(CONTROLLER_CLASS, PCWSTR::null()) {
            Ok(hwnd) => PostMessageW(Some(hwnd), notice_message(), WPARAM(notice as usize), LPARAM(0)).is_ok(),
            Err(_) => false,
        }
    }
}

/// True while a widget process holds the single-instance mutex.
pub fn widget_running() -> bool {
    // SAFETY: opening a named mutex only to see whether it exists; the handle
    // is closed right away.
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, INSTANCE_MUTEX) {
            Ok(handle) => {
                let _ = CloseHandle(handle);
                true
            }
            Err(_) => false,
        }
    }
}

/// Ask an open settings window to close (it may keep itself open to warn
/// about unsaved changes).
pub fn close_settings_window() {
    // SAFETY: plain window lookup and a posted message; a missing window
    // makes them fail harmlessly.
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), &HSTRING::from(SETTINGS_TITLE)) {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// True while a settings window is open.
pub fn settings_window_open() -> bool {
    // SAFETY: plain window lookup.
    unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(SETTINGS_TITLE)).is_ok() }
}

/// Bring an already open settings window to the front. Returns false when
/// there is none.
pub fn focus_settings_window() -> bool {
    // SAFETY: plain window lookups and activation on a top-level window.
    unsafe {
        let Ok(hwnd) = FindWindowW(PCWSTR::null(), &HSTRING::from(SETTINGS_TITLE)) else {
            return false;
        };
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
        true
    }
}

/// Open the settings window (or focus it if it is already open).
pub fn open_settings() {
    if focus_settings_window() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    // SAFETY: lets the child process take the foreground for its window.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    let _ = std::process::Command::new(exe)
        .arg("--settings")
        // DETACHED_PROCESS: no console window for the child.
        .creation_flags(0x0000_0008)
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_round_trip_through_wparam() {
        for notice in [Notice::SettingsChanged, Notice::RefreshNow, Notice::StartUpdate, Notice::Exit] {
            assert_eq!(Notice::from_wparam(notice as usize), Some(notice));
        }
        assert_eq!(Notice::from_wparam(0), None);
        assert_eq!(Notice::from_wparam(5), None);
    }
}
