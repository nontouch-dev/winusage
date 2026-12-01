//! Notification-area icon and the shared right-click menu.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_RESPECT_QUIET_TIME, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, HICON,
    HMENU, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, PostMessageW, SM_CXSMICON, SetForegroundWindow, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR};

const TRAY_ID: u32 = 1;

pub struct Tray {
    hwnd: HWND,
    callback_msg: u32,
    icon: HICON,
    /// Which icon is loaded: true = for a light taskbar.
    light: bool,
    tip: String,
    /// False until the shell accepted the icon (it may not be ready at sign-in).
    registered: bool,
}

/// Icon resources embedded by build.rs: 1 = black frame (light taskbar),
/// 2 = white frame (dark taskbar).
fn load_icon(light: bool) -> HICON {
    let resource = if light { 1 } else { 2 };
    // SAFETY: loads an icon resource from our own module.
    unsafe {
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
        let module = GetModuleHandleW(None).ok();
        LoadImageW(
            module.map(|m| m.into()),
            PCWSTR(resource as *const u16),
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
        .map(|h| HICON(h.0))
        .unwrap_or_default()
    }
}

impl Tray {
    pub fn new(hwnd: HWND, callback_msg: u32, light: bool) -> Self {
        let mut tray = Self {
            hwnd,
            callback_msg,
            icon: load_icon(light),
            light,
            tip: "WinUsage".into(),
            registered: false,
        };
        tray.add();
        tray
    }

    /// Switch between the black and white icon when the taskbar theme changes.
    pub fn set_light(&mut self, light: bool) {
        if light == self.light {
            return;
        }
        let old = self.icon;
        self.icon = load_icon(light);
        self.light = light;
        self.add();
        // SAFETY: the shell keeps its own copy; the old handle is ours to free.
        unsafe {
            let _ = DestroyIcon(old);
        }
    }

    /// Retry registration if the shell was not ready earlier.
    pub fn ensure(&mut self) {
        if !self.registered {
            self.add();
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: self.callback_msg,
            hIcon: self.icon,
            ..Default::default()
        };
        let wide: Vec<u16> = self.tip.encode_utf16().take(data.szTip.len() - 1).collect();
        data.szTip[..wide.len()].copy_from_slice(&wide);
        data
    }

    /// (Re-)register the icon, e.g. after Explorer restarts.
    pub fn add(&mut self) {
        let data = self.data();
        // SAFETY: `data` is fully initialised and outlives the call.
        unsafe {
            self.registered = Shell_NotifyIconW(NIM_MODIFY, &data).as_bool()
                || Shell_NotifyIconW(NIM_ADD, &data).as_bool();
        }
    }

    pub fn set_tip(&mut self, tip: &str) {
        if self.tip != tip {
            self.tip = tip.to_string();
            self.add();
        }
    }

    /// Show a notification from the tray icon (a toast on Windows 10/11).
    /// Clicking it sends `NIN_BALLOONUSERCLICK` to the callback message.
    /// False when the shell did not take it (icon not registered yet).
    pub fn notify(&self, title: &str, text: &str) -> bool {
        let mut data = self.data();
        data.uFlags |= NIF_INFO;
        data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
        let copy = |dst: &mut [u16], src: &str| {
            let wide: Vec<u16> = src.encode_utf16().take(dst.len() - 1).collect();
            dst[..wide.len()].copy_from_slice(&wide);
        };
        copy(&mut data.szInfoTitle, title);
        copy(&mut data.szInfo, text);
        // SAFETY: as in `add`.
        self.registered && unsafe { Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() }
    }

    pub fn remove(&self) {
        let data = self.data();
        // SAFETY: as in `add`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        }
    }
}

pub enum MenuItem {
    Item { id: usize, text: String, checked: bool },
    /// Greyed text that cannot be chosen (the version line).
    Label { text: String },
    Submenu { text: String, items: Vec<MenuItem> },
    Separator,
}

fn append(menu: HMENU, items: &[MenuItem]) {
    // SAFETY: `menu` is a live menu handle; strings outlive each call.
    unsafe {
        for item in items {
            match item {
                MenuItem::Item { id, text, checked } => {
                    let flags = MF_STRING | if *checked { MF_CHECKED } else { MF_UNCHECKED };
                    let _ = AppendMenuW(menu, flags, *id, &HSTRING::from(text.as_str()));
                }
                MenuItem::Label { text } => {
                    let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &HSTRING::from(text.as_str()));
                }
                MenuItem::Submenu { text, items } => {
                    if let Ok(sub) = CreatePopupMenu() {
                        append(sub, items);
                        let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, &HSTRING::from(text.as_str()));
                    }
                }
                MenuItem::Separator => {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
            }
        }
    }
}

/// Show a popup menu at the cursor and return the chosen id (0 = none).
/// This runs a nested message loop: callers must not hold app state borrows.
pub fn show_menu(owner: HWND, items: &[MenuItem]) -> usize {
    // SAFETY: standard popup-menu sequence on our own window.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return 0 };
        append(menu, items);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Required so the menu closes when clicking elsewhere.
        let _ = SetForegroundWindow(owner);
        let chosen = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD, pt.x, pt.y, None, owner, None);
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    }
}
