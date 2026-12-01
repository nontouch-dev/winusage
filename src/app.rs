//! Windows, timers and message handling.
//!
//! Two windows: a hidden top-level *controller* (receives tray callbacks,
//! timers, `TaskbarCreated`, setting changes) and the layered *widget* that
//! lives as a child of the chosen taskbar. All work happens in `reconcile`,
//! which is idempotent and runs every 2 s plus on relevant events.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, PAINTSTRUCT,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::NIN_BALLOONUSERCLICK;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowRect, HTCLIENT, HTTRANSPARENT, HWND_TOP, HWND_TOPMOST, IDC_ARROW, IsWindow, IsWindowVisible, KillTimer, LoadCursorW, MA_NOACTIVATE, MSG,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetTimer, SetWindowPos, ShowWindow, TranslateMessage,
    WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT,
    WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::card::CardState;
use crate::occupancy::{self, Sample};
use crate::poller::{self, Command, Poller};
use crate::render::{self, Block, Frame, Renderer, WidgetState};
use crate::providers::{self, Provider};
use std::collections::BTreeMap;
use crate::settings::{Appearance, POLL_PRESETS_MIN, Settings};
use crate::taskbar::{self, Taskbar};
use crate::time::{format_duration_long, seconds_until};
use crate::tray::{self, MenuItem, Tray};
use crate::usage::{FetchError, LimitWindow, Usage};
use crate::{system, update, winget};

const WM_APP_USAGE: u32 = WM_APP + 1;
const WM_APP_TRAY: u32 = WM_APP + 2;
const WM_APP_TRAY_DISPATCH: u32 = WM_APP + 3;
const WM_APP_OCCUPANCY: u32 = WM_APP + 4;
const WM_APP_MENU: u32 = WM_APP + 5;
const WM_APP_RECONCILE: u32 = WM_APP + 6;
/// The mouse moved over the widget or left it (see `HOVER_X`).
const WM_APP_HOVER: u32 = WM_APP + 7;
/// The update thread looked for a new release (see `update::spawn`).
const WM_APP_UPDATE: u32 = WM_APP + 8;
/// Not in windows-rs' WindowsAndMessaging module (it lives under Controls).
const WM_MOUSELEAVE: u32 = 0x02A3;

const TIMER_WATCH: usize = 1;
const TIMER_RECONCILE: usize = 2;
const WATCH_MS: u32 = 2_000;
/// Shows the hover card once the mouse has rested on a block.
const TIMER_CARD: usize = 3;
const CARD_DELAY_MS: u32 = 350;

const ID_REFRESH: usize = 1;
const ID_EXIT: usize = 2;
const ID_SETTINGS: usize = 5;
const ID_SHOW: usize = 3;
const ID_STARTUP: usize = 4;
const ID_UPDATE: usize = 6;
const ID_INTERVAL_BASE: usize = 100;
const ID_DISPLAY_BASE: usize = 200;

use crate::ipc::{self, CONTROLLER_CLASS, Notice};
const WIDGET_CLASS: PCWSTR = w!("WinUsage.Widget");
const CARD_CLASS: PCWSTR = w!("WinUsage.Card");

static CONTROLLER: AtomicIsize = AtomicIsize::new(0);
static EXITING: AtomicBool = AtomicBool::new(false);
/// Mouse x in widget pixels, or -1 when the mouse is not over the widget.
static HOVER_X: AtomicI32 = AtomicI32::new(-1);
/// A WM_APP_HOVER is queued; coalesces mouse moves.
static HOVER_POSTED: AtomicBool = AtomicBool::new(false);
/// TrackMouseEvent(TME_LEAVE) is armed for the widget.
static TRACKING: AtomicBool = AtomicBool::new(false);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// What one provider block looks like (for change detection).
#[derive(Clone, PartialEq)]
struct BlockKey {
    id: &'static str,
    rows: Vec<(String, String, Option<i64>)>,
    stale: bool,
    color: [u8; 3],
}

/// Everything that decides how the frame looks; re-render only on change.
#[derive(Clone, PartialEq)]
struct FrameKey {
    blocks: Vec<BlockKey>,
    height: i32,
    scale_bits: u32,
    dark: bool,
    look: Appearance,
    compact: u8,
}

impl FrameKey {
    /// The same content at the full layout (compact levels share content).
    fn compact_free(&self) -> FrameKey {
        FrameKey { compact: 0, ..self.clone() }
    }
}

/// Latest poll outcome for one provider.
#[derive(Default)]
struct ProviderState {
    usage: Option<Usage>,
    error: Option<FetchError>,
    /// When `usage` last came in.
    updated: Option<SystemTime>,
}

struct App {
    controller: HWND,
    widget: Option<HWND>,
    renderer: Renderer,
    settings: Settings,
    /// One polling thread per enabled provider.
    pollers: BTreeMap<&'static str, Poller>,
    states: BTreeMap<&'static str, ProviderState>,
    tray: Tray,
    occupancy: occupancy::Shared,
    /// Rendered frames for the current content, one per compact level tried.
    frames: Vec<(FrameKey, Frame)>,
    /// Key of the frame currently shown.
    frame_key: Option<FrameKey>,
    /// Hidden because even the most compact layout does not fit.
    no_room: bool,
    /// Taskbar we are hosted in, and its last good thickness (auto-hide on
    /// some shells collapses the bar to a reveal strip).
    host: Option<(isize, i32)>,
    /// Last measured free space inside `host`: (x, width); `None` = no room.
    slot: Option<(isize, Option<(i32, i32)>)>,
    /// Hover card window (created on first use).
    card: Option<HWND>,
    card_shown: bool,
    /// Provider block under the mouse.
    hover: Option<&'static str>,
    /// Newer release to offer in the menu.
    update: Option<update::Release>,
}

fn controller_hwnd() -> HWND {
    HWND(CONTROLLER.load(Ordering::Relaxed) as *mut _)
}

fn post(msg: u32) {
    // SAFETY: posting to our own controller window.
    unsafe {
        let _ = PostMessageW(Some(controller_hwnd()), msg, WPARAM(0), LPARAM(0));
    }
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| cell.try_borrow_mut().ok().and_then(|mut guard| guard.as_mut().map(f)))
}

fn percent_key(w: Option<&LimitWindow>) -> Option<i64> {
    w.map(|w| (w.percent * 10.0).round() as i64)
}

/// "Claude 5h 30% (2h 13m) · 7d 4% (6d 6h)" — one tooltip line per provider.
fn tooltip_line(provider: &Provider, state: &ProviderState, now: SystemTime) -> String {
    let short = provider.name.split_whitespace().next().unwrap_or(provider.name);
    if let Some(error) = state.error.as_ref().filter(|_| state.usage.is_none()) {
        return error.message(short);
    }
    let Some(usage) = &state.usage else {
        return format!("{short} \u{2026}");
    };
    let rows: Vec<String> = render::block_rows(provider, Some(usage))
        .into_iter()
        .filter_map(|(label, window)| {
            let w = window?;
            Some(match w.resets_at {
                Some(at) => format!("{label} {:.0}% ({})", w.percent, format_duration_long(seconds_until(at, now))),
                None => format!("{label} {:.0}%", w.percent),
            })
        })
        .collect();
    format!("{short} {}", rows.join(" \u{00b7} "))
}

impl App {
    fn drain_results(&mut self) {
        for (id, poller) in &self.pollers {
            while let Ok(result) = poller.results.try_recv() {
                let state = self.states.entry(id).or_default();
                match result {
                    Ok(usage) => {
                        state.usage = Some(usage);
                        state.error = None;
                        state.updated = Some(SystemTime::now());
                    }
                    Err(e) => state.error = Some(e),
                }
            }
        }
    }

    /// Start pollers for newly enabled providers, stop the rest.
    fn sync_pollers(&mut self) {
        let enabled = self.settings.enabled_providers();
        self.pollers.retain(|id, _| enabled.contains(id));
        self.states.retain(|id, _| enabled.contains(id));
        let interval = Duration::from_millis(self.settings.poll_interval_ms);
        for id in enabled {
            self.pollers
                .entry(id)
                .or_insert_with(|| poller::spawn(id, self.controller.0 as isize, WM_APP_USAGE, interval));
        }
    }

    fn send_all(&self, command: impl Fn() -> Command) {
        for poller in self.pollers.values() {
            poller.send(command());
        }
    }

    fn update_tooltip(&mut self) {
        let now = SystemTime::now();
        let mut tip = String::from("WinUsage");
        if self.no_room {
            // Shown first: the tooltip is cut off after ~127 characters.
            tip.push_str(" \u{2013} not enough room on the taskbar");
        }
        for id in self.settings.enabled_providers() {
            let Some(provider) = providers::get(id) else { continue };
            let empty = ProviderState::default();
            let state = self.states.get(id).unwrap_or(&empty);
            tip.push('\n');
            tip.push_str(&tooltip_line(provider, state, now));
        }
        self.tray.set_tip(&tip);
    }

    fn ensure_widget(&mut self) -> Option<HWND> {
        // SAFETY: IsWindow accepts any handle.
        if let Some(hwnd) = self.widget.filter(|h| unsafe { IsWindow(Some(*h)).as_bool() }) {
            return Some(hwnd);
        }
        // SAFETY: class registered in `run`; creates a hidden layered popup
        // that `taskbar::embed` turns into a taskbar child.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
                WIDGET_CLASS,
                w!("WinUsage"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                GetModuleHandleW(None).ok().map(|m| m.into()),
                None,
            )
        }
        .ok()?;
        self.widget = Some(hwnd);
        self.host = None;
        self.frame_key = None;
        // A destroyed widget never got its WM_MOUSELEAVE.
        TRACKING.store(false, Ordering::Relaxed);
        HOVER_X.store(-1, Ordering::Relaxed);
        Some(hwnd)
    }

    fn hide_widget(&self) {
        if let Some(hwnd) = self.widget {
            // SAFETY: hiding our own window.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    fn fresh_sample(&self, bar: &Taskbar) -> Option<Sample> {
        let sample = self.occupancy.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
        (sample.taskbar == bar.hwnd.0 as isize
            && sample.taken.elapsed() <= occupancy::MAX_AGE
            && sample.bounds == bar.rect)
            .then_some(sample)
    }

    fn reconcile(&mut self) {
        self.place_widget();
        self.refresh_card();
    }

    /// The block id under widget pixel `x` in the frame on screen.
    fn hit_at(&self, x: i32) -> Option<&'static str> {
        let key = self.frame_key.as_ref()?;
        let (_, frame) = self.frames.iter().find(|(k, _)| k == key)?;
        frame.hits.iter().find(|(_, left, right)| (*left..*right).contains(&x)).map(|(id, ..)| *id)
    }

    /// Mouse moved over the widget or left it.
    fn on_hover(&mut self) {
        let x = HOVER_X.load(Ordering::Relaxed);
        if x < 0 {
            self.hover = None;
            self.hide_card();
            return;
        }
        // Between blocks: keep whatever is showing.
        let Some(id) = self.hit_at(x) else { return };
        if self.hover == Some(id) {
            return;
        }
        self.hover = Some(id);
        if self.card_shown {
            self.show_card();
        } else {
            // SAFETY: one-shot timer on our own window.
            unsafe {
                SetTimer(Some(self.controller), TIMER_CARD, CARD_DELAY_MS, None);
            }
        }
    }

    fn on_card_timer(&mut self) {
        if self.hover.is_some() && HOVER_X.load(Ordering::Relaxed) >= 0 {
            self.show_card();
        }
    }

    /// Keep an open card current (new data, countdowns), or close it when
    /// its block went away.
    fn refresh_card(&mut self) {
        if !self.card_shown {
            return;
        }
        // SAFETY: IsWindowVisible accepts any handle.
        let visible = self.widget.is_some_and(|w| unsafe { IsWindowVisible(w).as_bool() });
        let enabled = self.hover.is_some_and(|id| self.settings.is_enabled(id));
        if visible && enabled && HOVER_X.load(Ordering::Relaxed) >= 0 {
            self.show_card();
        } else {
            self.hover = None;
            self.hide_card();
        }
    }

    fn hide_card(&mut self) {
        // SAFETY: our own timer and window.
        unsafe {
            let _ = KillTimer(Some(self.controller), TIMER_CARD);
            if self.card_shown {
                if let Some(card) = self.card {
                    let _ = ShowWindow(card, SW_HIDE);
                }
            }
        }
        self.card_shown = false;
    }

    fn ensure_card(&mut self) -> Option<HWND> {
        // SAFETY: IsWindow accepts any handle.
        if let Some(hwnd) = self.card.filter(|h| unsafe { IsWindow(Some(*h)).as_bool() }) {
            return Some(hwnd);
        }
        // SAFETY: class registered in `run`. Click-through, never activated.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT,
                CARD_CLASS,
                w!("WinUsage"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                GetModuleHandleW(None).ok().map(|m| m.into()),
                None,
            )
        }
        .ok()?;
        self.card = Some(hwnd);
        self.card_shown = false;
        Some(hwnd)
    }

    /// Draw the card for `hover` and put it above (or below) its block.
    fn show_card(&mut self) {
        let (Some(id), Some(widget)) = (self.hover, self.widget) else { return };
        let Some(provider) = providers::get(id) else { return };
        let Some(card) = self.ensure_card() else { return };
        // SAFETY: plain query on our own window.
        let dpi = unsafe { GetDpiForWindow(widget) };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let empty = ProviderState::default();
        let state = self.states.get(id).unwrap_or(&empty);
        let short = provider.name.split_whitespace().next().unwrap_or(provider.name);
        let card_state = CardState {
            provider,
            usage: state.usage.as_ref(),
            color: self.settings.color(id),
            dark: !system::taskbar_is_light(),
            now: SystemTime::now(),
            updated: state.updated,
            error: state.error.as_ref().map(|e| e.message(short)),
            thai: self.settings.language == "th",
        };
        let Ok(frame) = self.renderer.render_card(&card_state, scale) else { return };
        let Some(at) = self.card_position(widget, id, &frame, scale) else { return };
        let _ = render::present_at(card, &frame, at);
        if !self.card_shown {
            // SAFETY: showing our own window without activating it.
            unsafe {
                let _ = SetWindowPos(
                    card,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            self.card_shown = true;
        }
    }

    /// Screen position for a card of `frame`'s size: centred on the block,
    /// just outside the taskbar, kept on the monitor.
    fn card_position(&self, widget: HWND, id: &str, frame: &Frame, scale: f32) -> Option<POINT> {
        let key = self.frame_key.as_ref()?;
        let (_, shown) = self.frames.iter().find(|(k, _)| k == key)?;
        let &(_, left, right) = shown.hits.iter().find(|(hit, ..)| *hit == id)?;
        let (host, _) = self.host?;
        let mut widget_rect = RECT::default();
        let mut bar = RECT::default();
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: plain queries with valid out pointers; stale handles just fail.
        unsafe {
            GetWindowRect(widget, &mut widget_rect).ok()?;
            GetWindowRect(HWND(host as *mut _), &mut bar).ok()?;
            if !GetMonitorInfoW(MonitorFromWindow(widget, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
                return None;
            }
        }
        let monitor = info.rcMonitor;
        let gap = (8.0 * scale).round() as i32;
        let centre = widget_rect.left + (left + right) / 2;
        let max_x = (monitor.right - gap - frame.width).max(monitor.left + gap);
        let x = (centre - frame.width / 2).clamp(monitor.left + gap, max_x);
        // Taskbar in the lower half: card above it; otherwise below.
        let y = if bar.top + bar.bottom > monitor.top + monitor.bottom {
            bar.top - gap - frame.height
        } else {
            bar.bottom + gap
        };
        Some(POINT { x, y })
    }

    fn place_widget(&mut self) {
        self.drain_results();
        self.tray.ensure();
        // Black icon on a light taskbar, white on a dark one.
        self.tray.set_light(system::taskbar_is_light());
        self.update_tooltip();

        let bars = taskbar::taskbars();
        let Some(bar) = taskbar::choose(&bars, self.settings.monitor_device.as_deref()) else {
            self.hide_widget();
            return;
        };
        let bar_id = bar.hwnd.0 as isize;
        occupancy::TARGET.store(bar_id, Ordering::Relaxed);
        if !self.settings.widget_visible || !bar.horizontal() {
            self.hide_widget();
            return;
        }

        let scale = bar.scale();
        let min_thickness = (16.0 * scale) as i32;
        let thickness = match self.host {
            _ if bar.thickness() >= min_thickness => bar.thickness(),
            Some((id, t)) if id == bar_id => t,
            _ => return, // collapsed and nothing known yet; try again later
        };
        let margin_y = (3.0 * scale).round() as i32;
        let height = thickness - 2 * margin_y;

        let Some(widget) = self.ensure_widget() else { return };

        // Frame
        let now = SystemTime::now();
        let dark = !system::taskbar_is_light();
        let empty = ProviderState::default();
        let blocks: Vec<Block> = self
            .settings
            .enabled_providers()
            .into_iter()
            .filter_map(providers::get)
            .map(|provider| {
                let state = self.states.get(provider.id).unwrap_or(&empty);
                Block {
                    provider,
                    usage: state.usage.as_ref(),
                    stale: state.error.is_some() && state.usage.is_some(),
                    color: self.settings.color(provider.id),
                }
            })
            .collect();
        let base_key = FrameKey {
            blocks: blocks
                .iter()
                .map(|b| BlockKey {
                    id: b.provider.id,
                    rows: render::block_rows(b.provider, b.usage)
                        .into_iter()
                        .map(|(label, w)| (label, render::row_text(w, now), percent_key(w)))
                        .collect(),
                    stale: b.stale,
                    color: b.color,
                })
                .collect(),
            height,
            scale_bits: scale.to_bits(),
            dark,
            look: self.settings.appearance.clone(),
            compact: 0,
        };

        // Free space: measured when the bar is fully shown, otherwise keep
        // the last measurement for this bar (unknown = assume it fits).
        let margin_x = (8.0 * scale).round() as i32;
        let bar_width = bar.rect.right - bar.rect.left;
        let space = if let Some(sample) = self.fresh_sample(&bar) {
            let rel = |r: &RECT| (r.left - sample.bounds.left, r.right - sample.bounds.left);
            let occupied: Vec<_> = sample.occupied.iter().map(rel).collect();
            let tray: Vec<_> = sample.tray.iter().map(rel).collect();
            occupancy::free_space(&occupied, &tray, margin_x, bar_width)
        } else {
            match self.slot {
                Some((id, space)) if id == bar_id => space,
                _ => Some((margin_x, i32::MAX)),
            }
        };
        self.slot = Some((bar_id, space));
        self.host = Some((bar_id, thickness));

        // Widest layout that fits: full, then no reset time, then shorter
        // bars, then logo and bars only. Frames are cached per level.
        if self.frames.first().is_some_and(|(k, _)| k.compact_free() != base_key) {
            self.frames.clear();
        }
        let room = space.map_or(0, |(_, room)| room);
        let mut chosen = None;
        for compact in 0..=render::MAX_COMPACT {
            let key = FrameKey { compact, ..base_key.clone() };
            let index = match self.frames.iter().position(|(k, _)| *k == key) {
                Some(i) => i,
                None => {
                    let state = WidgetState {
                        blocks: blocks.iter().map(Block::clone).collect(),
                        now,
                        dark,
                        look: &self.settings.appearance,
                        compact,
                    };
                    let Ok(frame) = self.renderer.render(&state, height, scale) else { return };
                    self.frames.push((key, frame));
                    self.frames.len() - 1
                }
            };
            if self.frames[index].1.width <= room {
                chosen = Some(index);
                break;
            }
        }
        self.no_room = chosen.is_none();
        let (Some(index), Some((x, _))) = (chosen, space) else {
            self.hide_widget();
            return;
        };
        let need_present = self.frame_key.as_ref() != Some(&self.frames[index].0);
        if need_present {
            self.frame_key = Some(self.frames[index].0.clone());
        }
        let frame = &self.frames[index].1;
        let width = frame.width;
        let y = (thickness - height) / 2;

        let reparented = taskbar::embed(widget, bar.hwnd);
        let desired = RECT { left: x, top: y, right: x + width, bottom: y + height };
        let placed = taskbar::child_placement(widget, bar.hwnd)
            .is_some_and(|(rect, on_top, visible)| rect == desired && on_top && visible);
        if need_present || reparented {
            let _ = render::present(widget, frame);
        }
        if reparented || !placed {
            // SAFETY: positioning our own child window inside the taskbar.
            unsafe {
                let _ = SetWindowPos(
                    widget,
                    Some(HWND_TOP),
                    x,
                    y,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if reparented {
                let _ = render::present(widget, frame);
            }
        }
    }

    fn menu_items(&self, bars: &[Taskbar]) -> Vec<MenuItem> {
        let current = taskbar::choose(bars, self.settings.monitor_device.as_deref());
        let intervals = POLL_PRESETS_MIN
            .iter()
            .enumerate()
            .map(|(i, &min)| MenuItem::Item {
                id: ID_INTERVAL_BASE + i,
                text: if min == 1 { "Every minute".into() } else { format!("Every {min} minutes") },
                checked: self.settings.poll_interval_ms == min * 60_000,
            })
            .collect();
        let displays = bars
            .iter()
            .enumerate()
            .map(|(i, b)| MenuItem::Item {
                id: ID_DISPLAY_BASE + i,
                text: b.label(),
                checked: current.as_ref().is_some_and(|c| c.hwnd == b.hwnd),
            })
            .collect();
        let mut items = vec![
            MenuItem::Label { text: format!("WinUsage {}", update::CURRENT) },
            MenuItem::Separator,
        ];
        if let Some(release) = &self.update {
            items.push(MenuItem::Item { id: ID_UPDATE, text: format!("Update to {}\u{2026}", release.version), checked: false });
            items.push(MenuItem::Separator);
        }
        items.extend([
            MenuItem::Item { id: ID_SETTINGS, text: "Settings\u{2026}".into(), checked: false },
            MenuItem::Separator,
            MenuItem::Item { id: ID_REFRESH, text: "Refresh now".into(), checked: false },
            MenuItem::Submenu { text: "Update interval".into(), items: intervals },
            MenuItem::Submenu { text: "Display".into(), items: displays },
            MenuItem::Separator,
            MenuItem::Item { id: ID_SHOW, text: "Show widget".into(), checked: self.settings.widget_visible },
            MenuItem::Item {
                id: ID_STARTUP,
                text: "Start with Windows".into(),
                checked: system::start_with_windows(),
            },
            MenuItem::Separator,
            MenuItem::Item { id: ID_EXIT, text: "Exit".into(), checked: false },
        ]);
        items
    }

    /// The update thread finished a round: remember a newer release for the
    /// menu and announce each new version once.
    fn on_update_check(&mut self) {
        self.update = update::pending(&self.settings);
        let Some(release) = &self.update else { return };
        let mut state = update::State::load();
        if state.notified == release.version {
            return;
        }
        let (title, text) = if self.settings.language == "th" {
            (format!("WinUsage {} พร้อมแล้ว", release.version), "คลิกเพื่อเปิดหน้าตั้งค่าและอัปเดต".to_string())
        } else {
            (format!("WinUsage {} is available", release.version), "Click to open Settings and update.".to_string())
        };
        // Try again next round if the tray icon is not up yet (early sign-in).
        if self.tray.notify(&title, &text) {
            state.notified = release.version.clone();
            state.save();
        }
    }

    fn apply_command(&mut self, id: usize, bars: &[Taskbar]) {
        match id {
            // An open settings window may hold unsaved changes and would keep
            // the exe busy: bring it up instead, its banner updates from there.
            ID_UPDATE => {
                if !ipc::focus_settings_window() {
                    self.update_now();
                }
            }
            ID_SETTINGS => ipc::open_settings(),
            ID_REFRESH => self.send_all(|| Command::RefreshNow),
            ID_SHOW => self.toggle_visible(),
            ID_STARTUP => system::set_start_with_windows(!system::start_with_windows()),
            ID_EXIT => self.exit(),
            id if (ID_INTERVAL_BASE..ID_INTERVAL_BASE + POLL_PRESETS_MIN.len()).contains(&id) => {
                let minutes = POLL_PRESETS_MIN[id - ID_INTERVAL_BASE];
                self.settings.poll_interval_ms = minutes * 60_000;
                self.settings.save();
                self.send_all(|| Command::SetInterval(Duration::from_secs(minutes * 60)));
            }
            id if (ID_DISPLAY_BASE..ID_DISPLAY_BASE + bars.len()).contains(&id) => {
                let bar = &bars[id - ID_DISPLAY_BASE];
                self.settings.monitor_device = Some(bar.monitor.device.clone());
                self.settings.save();
                self.slot = None;
                self.reconcile();
            }
            _ => {}
        }
    }

    /// Update to the offered release. A WinGet install starts the winget
    /// helper and exits (the helper starts WinUsage again); otherwise, or
    /// when the helper cannot start, open the release page.
    fn update_now(&mut self) {
        if let Some(exe) = winget::installed_exe()
            && winget::start_upgrade(&exe)
        {
            self.exit();
        } else if let Some(release) = &self.update {
            system::open_url(&release.url);
        }
    }

    fn toggle_visible(&mut self) {
        self.settings.widget_visible = !self.settings.widget_visible;
        self.settings.save();
        self.reconcile();
    }

    /// The settings window saved settings.json: apply what changed.
    fn reload_settings(&mut self) {
        let fresh = Settings::load();
        if fresh.poll_interval_ms != self.settings.poll_interval_ms {
            self.send_all(|| Command::SetInterval(Duration::from_millis(fresh.poll_interval_ms)));
        }
        if fresh.monitor_device != self.settings.monitor_device {
            self.slot = None;
        }
        self.settings = fresh;
        // "Check for Updates" may have been switched off.
        self.update = update::pending(&self.settings);
        self.sync_pollers();
        self.reconcile();
    }

    fn exit(&mut self) {
        EXITING.store(true, Ordering::Relaxed);
        self.tray.remove();
        // SAFETY: destroying our own windows; WM_DESTROY on the controller
        // ends the message loop.
        unsafe {
            if let Some(widget) = self.widget.take() {
                let _ = DestroyWindow(widget);
            }
            if let Some(card) = self.card.take() {
                let _ = DestroyWindow(card);
            }
            let _ = DestroyWindow(self.controller);
        }
    }
}

/// Show the menu without holding the app borrow (TrackPopupMenu pumps messages).
fn show_menu() {
    let Some((items, bars)) = with_app(|app| {
        app.hover = None;
        app.hide_card();
        let bars = taskbar::taskbars();
        (app.menu_items(&bars), bars)
    }) else {
        return;
    };
    let chosen = tray::show_menu(controller_hwnd(), &items);
    if chosen != 0 {
        with_app(|app| app.apply_command(chosen, &bars));
    }
}

fn schedule_reconcile() {
    // SAFETY: timer on our own window.
    unsafe {
        SetTimer(Some(controller_hwnd()), TIMER_RECONCILE, 150, None);
    }
}

thread_local! {
    static TASKBAR_CREATED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static NOTICE_MSG: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

unsafe extern "system" fn controller_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg != 0 && msg == TASKBAR_CREATED.with(|c| c.get()) {
        // Explorer restarted: the tray icon and the widget's parent are gone.
        with_app(|app| app.tray.add());
        schedule_reconcile();
        return LRESULT(0);
    }
    if msg != 0 && msg == NOTICE_MSG.with(|c| c.get()) {
        // From the settings window process.
        match Notice::from_wparam(wparam.0) {
            Some(Notice::SettingsChanged) => {
                with_app(App::reload_settings);
            }
            Some(Notice::RefreshNow) => {
                with_app(|app| app.send_all(|| Command::RefreshNow));
            }
            Some(Notice::StartUpdate) => {
                with_app(App::update_now);
            }
            Some(Notice::Exit) => {
                with_app(App::exit);
            }
            None => {}
        }
        return LRESULT(0);
    }
    match msg {
        WM_APP_USAGE | WM_APP_OCCUPANCY | WM_APP_RECONCILE => {
            with_app(App::reconcile);
            LRESULT(0)
        }
        WM_APP_TRAY => {
            // Explorer can call back re-entrantly; handle it from the queue.
            // SAFETY: posting to ourselves.
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_TRAY_DISPATCH, wparam, lparam);
            }
            LRESULT(0)
        }
        WM_APP_TRAY_DISPATCH => {
            match (lparam.0 & 0xffff) as u32 {
                // Clicking the "new version" notification also opens Settings,
                // where the update banner is.
                WM_LBUTTONUP | NIN_BALLOONUSERCLICK => ipc::open_settings(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_MENU => {
            show_menu();
            LRESULT(0)
        }
        WM_APP_UPDATE => {
            with_app(App::on_update_check);
            LRESULT(0)
        }
        WM_APP_HOVER => {
            HOVER_POSTED.store(false, Ordering::Relaxed);
            with_app(App::on_hover);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_CARD => {
            // SAFETY: killing our own one-shot timer.
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_CARD);
            }
            with_app(App::on_card_timer);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_RECONCILE {
                // SAFETY: killing our own one-shot timer.
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_RECONCILE);
                }
            }
            with_app(App::reconcile);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
            schedule_reconcile();
            // SAFETY: default handling for the rest.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DESTROY => {
            // SAFETY: ends the message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn widget_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: validate the update region; layered windows draw via
            // UpdateLayeredWindow.
            unsafe {
                BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            post(WM_APP_MENU);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            HOVER_X.store((lparam.0 & 0xffff) as i16 as i32, Ordering::Relaxed);
            if !TRACKING.swap(true, Ordering::Relaxed) {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: valid struct for our own window.
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
            }
            if !HOVER_POSTED.swap(true, Ordering::Relaxed) {
                post(WM_APP_HOVER);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            TRACKING.store(false, Ordering::Relaxed);
            HOVER_X.store(-1, Ordering::Relaxed);
            if !HOVER_POSTED.swap(true, Ordering::Relaxed) {
                post(WM_APP_HOVER);
            }
            LRESULT(0)
        }
        // Do not let these bubble up to Explorer synchronously.
        WM_CONTEXTMENU | WM_MOUSEWHEEL => LRESULT(0),
        WM_DESTROY => {
            // Explorer destroys children of a dying taskbar: rebuild later.
            if !EXITING.load(Ordering::Relaxed) {
                post(WM_APP_RECONCILE);
            }
            LRESULT(0)
        }
        // SAFETY: default handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The hover card never takes the mouse or focus.
unsafe extern "system" fn card_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: default handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn run() -> i32 {
    // SAFETY: standard window-class registration and message loop on the
    // main thread.
    unsafe {
        let instance = GetModuleHandleW(None).ok().map(|m| m.into());
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let controller_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(controller_proc),
            hInstance: instance.unwrap_or_default(),
            lpszClassName: CONTROLLER_CLASS,
            ..Default::default()
        };
        let widget_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(widget_proc),
            hInstance: instance.unwrap_or_default(),
            hCursor: cursor,
            lpszClassName: WIDGET_CLASS,
            ..Default::default()
        };
        let card_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(card_proc),
            hInstance: instance.unwrap_or_default(),
            hCursor: cursor,
            lpszClassName: CARD_CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&controller_class) == 0
            || RegisterClassExW(&widget_class) == 0
            || RegisterClassExW(&card_class) == 0
        {
            return 1;
        }

        // A hidden top-level window (not message-only) so it receives the
        // TaskbarCreated broadcast.
        let Ok(controller) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CONTROLLER_CLASS,
            w!("WinUsage"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            instance,
            None,
        ) else {
            return 1;
        };
        CONTROLLER.store(controller.0 as isize, Ordering::Relaxed);
        TASKBAR_CREATED.with(|c| c.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
        NOTICE_MSG.with(|c| c.set(ipc::notice_message()));

        let settings = Settings::load();
        let occupancy: occupancy::Shared = Arc::new(Mutex::new(None));
        occupancy::spawn(occupancy.clone(), controller.0 as isize, WM_APP_OCCUPANCY);
        let Ok(renderer) = Renderer::new() else {
            return 1;
        };
        let tray = Tray::new(controller, WM_APP_TRAY, system::taskbar_is_light());

        APP.with(|cell| {
            *cell.borrow_mut() = Some(App {
                controller,
                widget: None,
                renderer,
                settings,
                pollers: BTreeMap::new(),
                states: BTreeMap::new(),
                tray,
                occupancy,
                frames: Vec::new(),
                frame_key: None,
                no_room: false,
                host: None,
                slot: None,
                card: None,
                card_shown: false,
                hover: None,
                update: None,
            })
        });

        with_app(App::sync_pollers);
        update::spawn(controller.0 as isize, WM_APP_UPDATE);
        SetTimer(Some(controller), TIMER_WATCH, WATCH_MS, None);
        with_app(App::reconcile);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|cell| cell.borrow_mut().take());
        0
    }
}
