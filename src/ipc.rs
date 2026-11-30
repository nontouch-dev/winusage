//! Talking between the taskbar process and the settings window process.
//!
//! The settings window runs as `winusage.exe --settings` (egui
//! owns its own event loop, so it cannot share the widget's message loop).
//! It saves settings.json and then posts a registered window message to the
//! widget's hidden controller window.

use std::os::windows::process::CommandExt;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, FindWindowW, IsIconic, PostMessageW,
    RegisterWindowMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Window class of the widget process's hidden controller window.
pub const CONTROLLER_CLASS: PCWSTR = w!("WinUsage.Controller");
/// Title of the settings window (also used to find and focus it).
pub const SETTINGS_TITLE: &str = "WinUsage Settings";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Notice {
    /// settings.json changed: reload it.
    SettingsChanged = 1,
    /// Fetch usage now.
    RefreshNow = 2,
}

impl Notice {
    pub fn from_wparam(value: usize) -> Option<Self> {
        match value {
            1 => Some(Self::SettingsChanged),
            2 => Some(Self::RefreshNow),
            _ => None,
        }
    }
}

/// The registered message id both processes use for `Notice`s.
pub fn notice_message() -> u32 {
    // SAFETY: static NUL-terminated name.
    unsafe { RegisterWindowMessageW(w!("WinUsage.Notice")) }
}

/// Tell the running widget process about a change. Does nothing when the
/// widget is not running.
pub fn notify_widget(notice: Notice) {
    // SAFETY: FindWindowW/PostMessageW with valid arguments; a missing window
    // just makes them fail.
    unsafe {
        if let Ok(hwnd) = FindWindowW(CONTROLLER_CLASS, PCWSTR::null()) {
            let _ = PostMessageW(Some(hwnd), notice_message(), WPARAM(notice as usize), LPARAM(0));
        }
    }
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
