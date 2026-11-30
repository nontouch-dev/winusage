//! Measures which parts of the taskbar are taken by buttons (UI Automation),
//! so the widget never covers Start, app buttons or the tray.
//! Adapted from Claude Code Usage Monitor's taskbar collision reader (MIT).

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    AutomationElementMode_None, CUIAutomation8, IUIAutomation2, IUIAutomationCacheRequest,
    IUIAutomationCondition, TreeScope_Descendants, TreeScope_Element,
    UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_CheckBoxControlTypeId, UIA_ClassNamePropertyId, UIA_ControlTypePropertyId,
    UIA_EditControlTypeId, UIA_IsOffscreenPropertyId, UIA_ListItemControlTypeId,
    UIA_MenuItemControlTypeId, UIA_ProcessIdPropertyId, UIA_RadioButtonControlTypeId,
    UIA_SplitButtonControlTypeId, UIA_TabItemControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible, PostMessageW};

use crate::taskbar::{Taskbar, intersect};

/// Samples older than this are ignored.
pub const MAX_AGE: Duration = Duration::from_secs(6);
const INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub struct Sample {
    pub taskbar: isize,
    /// Taskbar rect when sampled (screen coordinates).
    pub bounds: RECT,
    /// App controls (Start, search, task buttons...), screen coordinates.
    pub occupied: Vec<RECT>,
    /// Notification area, screen coordinates.
    pub tray: Vec<RECT>,
    pub taken: Instant,
}

pub type Shared = Arc<Mutex<Option<Sample>>>;

/// Which taskbar the sampler should look at (set by the UI thread).
pub static TARGET: AtomicIsize = AtomicIsize::new(0);

fn occupies_space(kind: UIA_CONTROLTYPE_ID) -> bool {
    [
        UIA_ButtonControlTypeId,
        UIA_SplitButtonControlTypeId,
        UIA_CheckBoxControlTypeId,
        UIA_RadioButtonControlTypeId,
        UIA_ListItemControlTypeId,
        UIA_TabItemControlTypeId,
        UIA_MenuItemControlTypeId,
        UIA_EditControlTypeId,
    ]
    .contains(&kind)
}

struct Reader {
    automation: IUIAutomation2,
    request: IUIAutomationCacheRequest,
    condition: IUIAutomationCondition,
}

impl Reader {
    fn new() -> windows::core::Result<Self> {
        // SAFETY: COM is initialised on this thread before Reader::new.
        unsafe {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(500)?;
            automation.SetTransactionTimeout(1000)?;
            let request = automation.CreateCacheRequest()?;
            request.SetTreeScope(TreeScope_Element)?;
            request.SetAutomationElementMode(AutomationElementMode_None)?;
            for property in [
                UIA_BoundingRectanglePropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_ControlTypePropertyId,
                UIA_ProcessIdPropertyId,
                UIA_ClassNamePropertyId,
            ] {
                request.AddProperty(property)?;
            }
            let condition = automation.CreateTrueCondition()?;
            Ok(Self { automation, request, condition })
        }
    }

    fn read(&self, bar: &Taskbar) -> windows::core::Result<Option<Sample>> {
        // SAFETY: UIA calls on a live COM object; HWNDs may be stale, which
        // only makes the calls fail.
        unsafe {
            if !IsWindowVisible(bar.hwnd).as_bool() || !bar.fully_shown() {
                return Ok(None);
            }
            let bounds = bar.rect;
            let root = self.automation.ElementFromHandle(bar.hwnd)?;
            let elements = root.FindAllBuildCache(TreeScope_Descendants, &self.condition, &self.request)?;
            let count = elements.Length()?;
            if count == 0 {
                return Ok(None);
            }
            let tray_rect = bar.tray_rect().and_then(|t| intersect(t, bounds));
            let own_pid = std::process::id() as i32;
            let mut occupied = Vec::new();
            let mut tray = Vec::new();
            let mut found = false;
            for i in 0..count {
                let element = elements.GetElement(i)?;
                if element.CachedProcessId()? == own_pid || !occupies_space(element.CachedControlType()?) {
                    continue;
                }
                found = true;
                if element.CachedIsOffscreen()?.as_bool() {
                    continue;
                }
                let Some(rect) = intersect(element.CachedBoundingRectangle()?, bounds) else {
                    continue;
                };
                let in_tray = element.CachedClassName()?.to_string().starts_with("SystemTray.")
                    || tray_rect.is_some_and(|t| intersect(rect, t) == Some(rect));
                if in_tray {
                    tray.push(rect);
                } else {
                    occupied.push(rect);
                }
            }
            if !found {
                return Ok(None);
            }
            if let Some(t) = tray_rect {
                tray.push(t);
            }
            // Reject a tree captured while the bar moved (auto-hide, DPI).
            let mut now = RECT::default();
            if GetWindowRect(bar.hwnd, &mut now).is_err() || now != bounds {
                return Ok(None);
            }
            Ok(Some(Sample {
                taskbar: bar.hwnd.0 as isize,
                bounds,
                occupied,
                tray,
                taken: Instant::now(),
            }))
        }
    }
}

/// Start the sampler thread. It posts `notify_msg` to `notify_hwnd` after
/// each new sample.
pub fn spawn(shared: Shared, notify_hwnd: isize, notify_msg: u32) {
    std::thread::spawn(move || {
        // SAFETY: initialise COM for this thread only.
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            return;
        }
        loop {
            let Ok(reader) = Reader::new() else {
                std::thread::sleep(INTERVAL);
                continue;
            };
            loop {
                let target = TARGET.load(Ordering::Relaxed);
                let bar = crate::taskbar::taskbars()
                    .into_iter()
                    .find(|b| b.hwnd.0 as isize == target);
                if let Some(bar) = bar {
                    match reader.read(&bar) {
                        Ok(Some(sample)) => {
                            *shared.lock().unwrap_or_else(|e| e.into_inner()) = Some(sample);
                            // SAFETY: posting to a window owned by the UI thread.
                            unsafe {
                                let _ = PostMessageW(
                                    Some(HWND(notify_hwnd as *mut _)),
                                    notify_msg,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                        }
                        Ok(None) => {}
                        Err(_) => break, // recreate the UIA client
                    }
                }
                std::thread::sleep(INTERVAL);
            }
            std::thread::sleep(INTERVAL);
        }
    });
}

/// Take one sample synchronously (for `--dump-taskbars`).
pub fn spawn_once_for_debug(shared: &Shared, bar: &Taskbar) {
    // SAFETY: initialise COM for this thread (idempotent on repeat calls).
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if let Ok(reader) = Reader::new() {
        if let Ok(Some(sample)) = reader.read(bar) {
            *shared.lock().unwrap_or_else(|e| e.into_inner()) = Some(sample);
        }
    }
}

/// Where the widget goes, as an x offset from the taskbar's left edge.
///
/// `occupied` and `tray` are x ranges relative to the taskbar's left edge.
/// Starts at `margin`; if controls begin at the left edge (left-aligned
/// taskbar, Start button), skips past that contiguous run. Returns `None`
/// when the widget would overlap a control or the tray.
#[cfg(test)]
pub fn left_slot(occupied: &[(i32, i32)], tray: &[(i32, i32)], width: i32, margin: i32, bar_width: i32) -> Option<i32> {
    free_space(occupied, tray, margin, bar_width).filter(|&(_, room)| width <= room).map(|(x, _)| x)
}

/// Where the widget can start (`x`) and how wide it may be there before it
/// would touch a control or the tray, keeping `margin` on both sides.
/// `None` when there is no room at all.
pub fn free_space(occupied: &[(i32, i32)], tray: &[(i32, i32)], margin: i32, bar_width: i32) -> Option<(i32, i32)> {
    let mut ranges: Vec<(i32, i32)> = occupied.iter().copied().filter(|(l, r)| r > l).collect();
    ranges.sort();
    let mut x = margin;
    for &(l, r) in &ranges {
        if l < x + margin {
            x = x.max(r + margin);
        } else {
            break;
        }
    }
    let tray_left = tray.iter().map(|t| t.0).min().unwrap_or(bar_width);
    let next_control = ranges.iter().map(|&(l, _)| l).filter(|&l| l >= x).min().unwrap_or(bar_width);
    let limit = next_control.min(tray_left).min(bar_width + margin);
    let room = limit - margin - x;
    (room > 0).then_some((x, room))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_left_side_uses_margin() {
        // Centred Windows 11 icons from 815 to 996, tray from 1630.
        let occupied = [(815, 852), (852, 900), (900, 996)];
        assert_eq!(left_slot(&occupied, &[(1630, 1920)], 220, 8, 1920), Some(8));
    }

    #[test]
    fn skips_left_aligned_start_and_buttons() {
        let occupied = [(0, 48), (48, 96), (98, 146), (600, 640)];
        assert_eq!(left_slot(&occupied, &[], 220, 8, 1920), Some(154));
    }

    #[test]
    fn hides_when_centred_icons_reach_the_widget() {
        let occupied = [(150, 1500)];
        assert_eq!(left_slot(&occupied, &[(1630, 1920)], 220, 8, 1920), None);
    }

    #[test]
    fn free_space_before_centred_icons() {
        // This machine: app buttons from 780, tray from 1630.
        let occupied = [(780, 817), (817, 1141)];
        assert_eq!(free_space(&occupied, &[(1630, 1920)], 8, 1920), Some((8, 764)));
        assert_eq!(left_slot(&occupied, &[(1630, 1920)], 764, 8, 1920), Some(8));
        assert_eq!(left_slot(&occupied, &[(1630, 1920)], 765, 8, 1920), None);
        // Left-aligned bar: room starts after the buttons, up to the tray.
        assert_eq!(free_space(&[(0, 48), (48, 96)], &[(1630, 1920)], 8, 1920), Some((104, 1518)));
    }

    #[test]
    fn hides_when_no_room_before_tray() {
        let occupied = [(0, 1500)];
        assert_eq!(left_slot(&occupied, &[(1630, 1920)], 220, 8, 1920), None);
    }
}
