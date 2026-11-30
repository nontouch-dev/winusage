//! `%APPDATA%\WinUsage\settings.json`
//!
//! Written by the tray menu (main process) and by the settings window
//! (`--settings` process); each side reloads when the other saves.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

pub const POLL_PRESETS_MIN: [u64; 4] = [1, 5, 15, 60];
const DEFAULT_POLL_MS: u64 = 5 * 60_000;
pub const MIN_POLL_MINUTES: u64 = 1;
pub const MAX_POLL_MINUTES: u64 = 24 * 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconStyle {
    /// Coloured logo only.
    #[default]
    Logo,
    /// Coloured rounded tile with a light or dark logo.
    Tile,
}

/// How the widget is drawn. Sizes are logical pixels at 100% scaling and
/// mirror the mockup's Appearance group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub show_icon: bool,
    pub icon_style: IconStyle,
    pub font_size: u32,
    pub icon_size: u32,
    pub icon_radius: u32,
    pub gap_after_icon: u32,
    pub gap_in_row: u32,
    pub bar_width: u32,
    pub bar_height: u32,
}

/// (min, max) for each numeric Appearance field, as in the mockup inputs.
pub mod limits {
    pub const FONT_SIZE: (u32, u32) = (6, 24);
    pub const ICON_SIZE: (u32, u32) = (8, 38);
    pub const ICON_RADIUS: (u32, u32) = (0, 19);
    pub const GAP_AFTER_ICON: (u32, u32) = (0, 40);
    pub const GAP_IN_ROW: (u32, u32) = (0, 20);
    pub const BAR_WIDTH: (u32, u32) = (20, 300);
    pub const BAR_HEIGHT: (u32, u32) = (1, 16);
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            show_icon: true,
            icon_style: IconStyle::Logo,
            font_size: 10,
            icon_size: 22,
            icon_radius: 5,
            gap_after_icon: 10,
            gap_in_row: 5,
            bar_width: 80,
            bar_height: 4,
        }
    }
}

impl Appearance {
    pub fn clamped(mut self) -> Self {
        let clamp = |v: &mut u32, (lo, hi): (u32, u32)| *v = (*v).clamp(lo, hi);
        clamp(&mut self.font_size, limits::FONT_SIZE);
        clamp(&mut self.icon_size, limits::ICON_SIZE);
        clamp(&mut self.icon_radius, limits::ICON_RADIUS);
        clamp(&mut self.gap_after_icon, limits::GAP_AFTER_ICON);
        clamp(&mut self.gap_in_row, limits::GAP_IN_ROW);
        clamp(&mut self.bar_width, limits::BAR_WIDTH);
        clamp(&mut self.bar_height, limits::BAR_HEIGHT);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// GDI device name of the monitor whose taskbar hosts the widget,
    /// e.g. `\\.\DISPLAY1`. `None` = primary taskbar.
    pub monitor_device: Option<String>,
    pub poll_interval_ms: u64,
    pub widget_visible: bool,
    /// Provider colours as `#rrggbb`, keyed by provider id (`"claude"`).
    /// Used for the logo and the bar fill.
    pub colors: BTreeMap<String, String>,
    /// Which providers are shown, keyed by provider id. Missing = off,
    /// except Claude, which is on unless switched off.
    pub providers: BTreeMap<String, bool>,
    /// Settings window language: `"en"` or `"th"`.
    pub language: String,
    /// Look for a newer release on GitHub once a day (see `update`).
    pub check_updates: bool,
    pub appearance: Appearance,
}

/// Claude brand orange (`#D97757`), as in `assets/logos/claude.svg`.
pub const DEFAULT_CLAUDE_COLOR: [u8; 3] = [0xD9, 0x77, 0x57];

impl Default for Settings {
    fn default() -> Self {
        Self {
            monitor_device: None,
            poll_interval_ms: DEFAULT_POLL_MS,
            widget_visible: true,
            providers: BTreeMap::new(),
            colors: BTreeMap::new(),
            language: "en".into(),
            check_updates: true,
            appearance: Appearance::default(),
        }
    }
}

pub fn hex_color([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

impl Settings {
    fn sanitized(mut self) -> Self {
        let ms = self.poll_interval_ms;
        if ms < MIN_POLL_MINUTES * 60_000 || ms > MAX_POLL_MINUTES * 60_000 || ms % 60_000 != 0 {
            self.poll_interval_ms = DEFAULT_POLL_MS;
        }
        if self.monitor_device.as_deref().is_some_and(|d| d.trim().is_empty()) {
            self.monitor_device = None;
        }
        if self.language != "th" {
            self.language = "en".into();
        }
        self.appearance = self.appearance.clamped();
        // Never end up with nothing to show.
        if self.enabled_providers().is_empty() {
            self.providers.insert("claude".into(), true);
        }
        self
    }

    /// A provider's colour from `colors`, or its brand default.
    pub fn color(&self, id: &str) -> [u8; 3] {
        self.colors
            .get(id)
            .and_then(|c| crate::render::parse_hex_color(c))
            .or_else(|| crate::providers::get(id).map(|p| p.color))
            .unwrap_or(DEFAULT_CLAUDE_COLOR)
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.providers.get(id).copied().unwrap_or(id == "claude")
    }

    /// Enabled provider ids in display order.
    pub fn enabled_providers(&self) -> Vec<&'static str> {
        crate::providers::PROVIDERS.iter().map(|p| p.id).filter(|id| self.is_enabled(id)).collect()
    }

    pub fn set_color(&mut self, id: &str, color: [u8; 3]) {
        self.colors.insert(id.to_string(), hex_color(color));
    }

    pub fn from_json(text: &str) -> Self {
        // Notepad and PowerShell 5 may save UTF-8 with a byte-order mark.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        serde_json::from_str::<Settings>(text).unwrap_or_default().sanitized()
    }

    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|text| Self::from_json(&text))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            // Write then rename so a crash never leaves a half-written file.
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

pub const APP_DIR: &str = "WinUsage";
/// Settings folders used by earlier builds, newest name first.
const LEGACY_APP_DIRS: [&str; 2] = ["OpenUsage", "ClaudeTaskbarUsage"];

fn path() -> Option<PathBuf> {
    Some(crate::paths::roaming_app_data()?.join(APP_DIR).join("settings.json"))
}

/// Copy settings from the newest pre-rename folder the first time WinUsage
/// runs. The old file is left in place so an older build still works.
pub fn migrate_legacy() {
    let (Some(new), Some(app_data)) = (path(), crate::paths::roaming_app_data()) else { return };
    if new.exists() {
        return;
    }
    let Some(old) = LEGACY_APP_DIRS.iter().map(|dir| app_data.join(dir).join("settings.json")).find(|p| p.exists())
    else {
        return;
    };
    if let Some(dir) = new.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::copy(&old, &new);
}

/// Last-modified time of settings.json, to notice saves by the other process.
pub fn modified() -> Option<SystemTime> {
    std::fs::metadata(path()?).ok()?.modified().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_sanitizing() {
        assert_eq!(Settings::from_json("garbage"), Settings::default());
        let s = Settings::from_json(r#"{"poll_interval_ms": 1234, "monitor_device": " ", "language": "fr"}"#);
        assert_eq!(s.poll_interval_ms, DEFAULT_POLL_MS);
        assert_eq!(s.monitor_device, None);
        assert_eq!(s.language, "en");
        assert!(s.widget_visible);
        assert!(s.check_updates, "files from before the update check keep it on");
        assert!(!Settings::from_json(r#"{"check_updates": false}"#).check_updates);
        let s = Settings::from_json(
            r#"{"poll_interval_ms": 900000, "monitor_device": "\\\\.\\DISPLAY1", "widget_visible": false, "extra": 1}"#,
        );
        assert_eq!(s.poll_interval_ms, 900_000);
        assert_eq!(s.monitor_device.as_deref(), Some(r"\\.\DISPLAY1"));
        assert!(!s.widget_visible);
    }

    #[test]
    fn colors_fall_back_to_brand_defaults() {
        assert_eq!(Settings::default().color("claude"), DEFAULT_CLAUDE_COLOR);
        let mut s = Settings::from_json(r##"{"colors": {"claude": "#10A37F", "grok": "nope"}}"##);
        assert_eq!(s.color("claude"), [0x10, 0xA3, 0x7F]);
        assert_eq!(s.color("grok"), [0xFF, 0xFF, 0xFF]);
        s.set_color("codex", [1, 2, 255]);
        assert_eq!(s.colors["codex"], "#0102ff");
        assert_eq!(s.color("codex"), [1, 2, 255]);
    }

    #[test]
    fn reads_files_saved_with_a_bom() {
        let s = Settings::from_json("\u{feff}{\"providers\": {\"codex\": true}}");
        assert_eq!(s.enabled_providers(), vec!["claude", "codex"]);
    }

    #[test]
    fn providers_default_to_claude_only() {
        let s = Settings::default();
        assert_eq!(s.enabled_providers(), vec!["claude"]);
        let s = Settings::from_json(r#"{"providers": {"claude": false, "copilot": true}}"#);
        assert_eq!(s.enabled_providers(), vec!["copilot"]);
        let none = Settings::from_json(r#"{"providers": {"claude": false}}"#);
        assert_eq!(none.enabled_providers(), vec!["claude"], "at least one stays on");
    }

    #[test]
    fn appearance_round_trips_and_clamps() {
        let s = Settings::from_json(
            r#"{"appearance": {"icon_style": "tile", "font_size": 99, "bar_width": 0, "show_icon": false}}"#,
        );
        assert_eq!(s.appearance.icon_style, IconStyle::Tile);
        assert_eq!(s.appearance.font_size, 24);
        assert_eq!(s.appearance.bar_width, 20);
        assert_eq!(s.appearance.icon_size, 22, "missing fields keep defaults");
        assert!(!s.appearance.show_icon);
        let again = Settings::from_json(&serde_json::to_string(&s).unwrap());
        assert_eq!(again, s);
    }
}
