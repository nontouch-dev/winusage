//! Locate taskbars, map them to monitors, and host the widget inside one.
//! The embedding technique is adapted from Claude Code Usage Monitor (MIT).

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONULL,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW, MapWindowPoints, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetParent, GetTopWindow,
    GetWindowLongW, GetWindowRect, HWND_TOP, MONITORINFOF_PRIMARY, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetParent, SetWindowLongW, SetWindowPos,
    WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};
use windows::core::{BOOL, w};

#[derive(Clone, Debug)]
pub struct Monitor {
    pub handle: HMONITOR,
    pub rect: RECT,
    pub device: String,
    pub primary: bool,
}

#[derive(Clone, Debug)]
pub struct Taskbar {
    pub hwnd: HWND,
    pub rect: RECT,
    pub monitor: Monitor,
}

impl Taskbar {
    pub fn horizontal(&self) -> bool {
        self.rect.right - self.rect.left >= self.rect.bottom - self.rect.top
    }

    pub fn thickness(&self) -> i32 {
        if self.horizontal() {
            self.rect.bottom - self.rect.top
        } else {
            self.rect.right - self.rect.left
        }
    }

    /// Effective DPI scale (DPI / 96) of the taskbar's monitor.
    pub fn scale(&self) -> f32 {
        let (mut x, mut y) = (96u32, 96u32);
        // SAFETY: valid monitor handle and out pointers.
        let ok = unsafe { GetDpiForMonitor(self.monitor.handle, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
        if ok.is_ok() && x > 0 { x as f32 / 96.0 } else { 1.0 }
    }

    /// The whole bar is on screen (not slid away by auto-hide).
    pub fn fully_shown(&self) -> bool {
        let visible = intersect(self.rect, self.monitor.rect);
        let shown = visible.map_or(0, |v| {
            if self.horizontal() { v.bottom - v.top } else { v.right - v.left }
        });
        self.thickness() > 2 && shown >= self.thickness()
    }

    /// Notification-area rect in screen coordinates, if the shell exposes it.
    pub fn tray_rect(&self) -> Option<RECT> {
        // SAFETY: FindWindowExW/GetWindowRect take valid handles and out pointers.
        unsafe {
            let tray = FindWindowExW(Some(self.hwnd), None, w!("TrayNotifyWnd"), None).ok()?;
            let mut rect = RECT::default();
            GetWindowRect(tray, &mut rect).ok()?;
            Some(rect)
        }
    }

    /// "Display 2 (primary)"
    pub fn label(&self) -> String {
        let number = self
            .monitor
            .device
            .trim_start_matches(r"\\.\DISPLAY")
            .parse::<u32>()
            .map(|n| format!("Display {n}"))
            .unwrap_or_else(|_| self.monitor.device.clone());
        if self.monitor.primary { format!("{number} (primary)") } else { number }
    }
}

pub fn intersect(a: RECT, b: RECT) -> Option<RECT> {
    let r = RECT {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    };
    (r.left < r.right && r.top < r.bottom).then_some(r)
}

fn contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn collect(handle: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the Vec pointer passed below, alive for the enumeration.
        unsafe {
            let list = &mut *(data.0 as *mut Vec<Monitor>);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(handle, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
                let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
                list.push(Monitor {
                    handle,
                    rect: info.monitorInfo.rcMonitor,
                    device: String::from_utf16_lossy(&info.szDevice[..len]),
                    primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                });
            }
            BOOL(1)
        }
    }
    let mut list: Vec<Monitor> = Vec::new();
    // SAFETY: the callback only touches `list` through the passed pointer.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut list as *mut _ as isize));
    }
    list.sort_by_key(|m| !m.primary);
    list
}

/// The monitor a taskbar belongs to. An auto-hidden bar sticks out past its
/// monitor's edge (and may overlap a neighbouring monitor), so prefer the
/// monitor whose edge the bar straddles from the inside.
fn monitor_for_bar(rect: RECT, monitors: &[Monitor]) -> Option<Monitor> {
    let horizontal = rect.right - rect.left >= rect.bottom - rect.top;
    let fully_inside = monitors.iter().find(|m| intersect(rect, m.rect) == Some(rect));
    if let Some(m) = fully_inside {
        return Some(m.clone());
    }
    let (cx, cy) = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
    let probes: [(i32, i32, fn(&RECT, &RECT) -> bool); 2] = if horizontal {
        [
            // Bottom-docked: top edge inside, bar runs past the monitor's bottom.
            (cx, rect.top, |m, r| m.bottom < r.bottom),
            // Top-docked: bottom edge inside, bar runs past the monitor's top.
            (cx, rect.bottom - 1, |m, r| m.top > r.top),
        ]
    } else {
        [
            (rect.left, cy, |m, r| m.right < r.right),
            (rect.right - 1, cy, |m, r| m.left > r.left),
        ]
    };
    for (x, y, sticks_out) in probes {
        if let Some(m) = monitors.iter().find(|m| contains(m.rect, x, y) && sticks_out(&m.rect, &rect)) {
            return Some(m.clone());
        }
    }
    // Fall back to the largest overlap, then the primary monitor.
    monitors
        .iter()
        .max_by_key(|m| intersect(rect, m.rect).map_or(0, |r| (r.right - r.left) * (r.bottom - r.top)))
        .cloned()
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: buffer is valid for its length.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

/// All taskbars, primary first.
pub fn taskbars() -> Vec<Taskbar> {
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the Vec pointer passed below.
        unsafe {
            let list = &mut *(data.0 as *mut Vec<HWND>);
            let class = class_name(hwnd);
            if class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd" {
                list.push(hwnd);
            }
            BOOL(1)
        }
    }
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only touches `handles` through the passed pointer.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut handles as *mut _ as isize));
    }
    let monitors = monitors();
    let mut bars: Vec<Taskbar> = handles
        .into_iter()
        .filter_map(|hwnd| {
            let mut rect = RECT::default();
            // SAFETY: valid out pointer.
            unsafe { GetWindowRect(hwnd, &mut rect).ok()? };
            let primary_bar = class_name(hwnd) == "Shell_TrayWnd";
            let monitor = if primary_bar {
                // Shell_TrayWnd always lives on the primary display.
                monitors.iter().find(|m| m.primary).cloned()
            } else {
                monitor_for_bar(rect, &monitors)
            }?;
            Some(Taskbar { hwnd, rect, monitor })
        })
        .collect();
    bars.sort_by_key(|b| (!b.monitor.primary, b.monitor.device.clone()));
    bars.dedup_by(|a, b| a.monitor.device == b.monitor.device);
    bars
}

/// The saved monitor's taskbar, else the primary one.
pub fn choose(bars: &[Taskbar], device: Option<&str>) -> Option<Taskbar> {
    device
        .and_then(|d| bars.iter().find(|b| b.monitor.device.eq_ignore_ascii_case(d)))
        .or_else(|| bars.iter().find(|b| b.monitor.primary))
        .or_else(|| bars.first())
        .cloned()
}

/// Make `hwnd` a layered child of `parent` (no-op when already hosted).
/// Returns true when the parent changed, so the caller must present again.
pub fn embed(hwnd: HWND, parent: HWND) -> bool {
    // SAFETY: style changes and SetParent on our own window; `parent` is a
    // shell window that may vanish, in which case the calls just fail.
    unsafe {
        let current = GetParent(hwnd).ok();
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let new_ex = (ex | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) & !WS_EX_TOPMOST.0;
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let new_style = (style & !WS_POPUP.0) | WS_CHILD.0 | WS_CLIPSIBLINGS.0;
        // Re-applying styles every tick would move the window each time and
        // make Windows re-show hidden mouse pointers; skip when unchanged.
        if current == Some(parent) && ex == new_ex && style == new_style {
            return false;
        }
        SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex as i32);
        SetWindowLongW(hwnd, GWL_STYLE, new_style as i32);
        let mut reparented = false;
        if current != Some(parent) {
            let _ = SetParent(hwnd, Some(parent));
            // Windows 11 can leave a reparented layered surface beneath the
            // taskbar's composition visual; toggling WS_EX_LAYERED rebinds it.
            if GetParent(hwnd).ok() == Some(parent) {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
                SetWindowLongW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as i32));
                SetWindowLongW(hwnd, GWL_EXSTYLE, ex);
                reparented = true;
            }
        }
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        reparented
    }
}

/// Current rect of `hwnd` in `parent` client coordinates, and whether it is
/// the top-most child.
pub fn child_placement(hwnd: HWND, parent: HWND) -> Option<(RECT, bool, bool)> {
    // SAFETY: valid handles and out pointers.
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok()?;
        let mut pts = [POINT { x: rect.left, y: rect.top }, POINT { x: rect.right, y: rect.bottom }];
        MapWindowPoints(None, Some(parent), &mut pts);
        let on_top = GetTopWindow(Some(parent)).ok() == Some(hwnd);
        // Own WS_VISIBLE flag only: the taskbar itself may be slid away.
        let visible = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0;
        Some((
            RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y },
            on_top,
            visible,
        ))
    }
}

/// Primary monitor rect (used when nothing else is known).
#[allow(dead_code)]
pub fn primary_monitor() -> HMONITOR {
    // SAFETY: no preconditions.
    unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
}

#[allow(dead_code)]
pub fn monitor_at(x: i32, y: i32) -> HMONITOR {
    // SAFETY: no preconditions.
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(device: &str, l: i32, t: i32, r: i32, b: i32, primary: bool) -> Monitor {
        Monitor {
            handle: HMONITOR::default(),
            rect: RECT { left: l, top: t, right: r, bottom: b },
            device: device.into(),
            primary,
        }
    }

    #[test]
    fn maps_auto_hidden_bars_to_their_own_monitor() {
        // This machine: DISPLAY2 primary on top, DISPLAY1 directly below.
        let monitors = [
            mon(r"\\.\DISPLAY2", 0, 0, 1920, 1080, true),
            mon(r"\\.\DISPLAY1", 0, 1080, 1920, 2280, false),
        ];
        let shown = RECT { left: 0, top: 2242, right: 1920, bottom: 2280 };
        assert_eq!(monitor_for_bar(shown, &monitors).unwrap().device, r"\\.\DISPLAY1");
        // Hidden secondary bar: 2 px left on DISPLAY1.
        let hidden = RECT { left: 0, top: 2278, right: 1920, bottom: 2316 };
        assert_eq!(monitor_for_bar(hidden, &monitors).unwrap().device, r"\\.\DISPLAY1");
        // A bar hidden off DISPLAY2's bottom overlaps DISPLAY1 more, but
        // belongs to DISPLAY2.
        let straddling = RECT { left: 0, top: 1078, right: 1920, bottom: 1116 };
        assert_eq!(monitor_for_bar(straddling, &monitors).unwrap().device, r"\\.\DISPLAY2");
    }
}
