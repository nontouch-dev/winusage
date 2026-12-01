//! The settings window (`--settings`), drawn with egui to match
//! `my-idea/setting.html`: dark flat panels, monospace text, thin borders,
//! white-on-hover buttons and a custom title bar.
//!
//! General and Provider changes save immediately; Appearance changes wait
//! for Apply. Every save notifies the widget process (see `ipc`).

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily,
    FontId, Key, Layout, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2, ViewportCommand, Role, WidgetInfo, vec2,
};

use crate::ipc::{self, Notice};
use crate::providers::{LOGO_MASK_SIZE, PROVIDERS};
use crate::settings::{self, Appearance, IconStyle, Settings, limits};
use crate::update::{self, Release};
use crate::{system, taskbar};

// ----- Look (values from setting.html; 1rem = 10px there) ---------------------

const BG: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
const LINE: Color32 = Color32::from_rgb(0x33, 0x34, 0x36);
const HEADER: Color32 = Color32::from_rgb(0x65, 0x66, 0x67);
const MUTED: Color32 = Color32::from_rgba_premultiplied(145, 145, 145, 153); // rgba(241,241,241,.6)
const HOVER_BG: Color32 = Color32::from_rgb(0x3a, 0x3b, 0x3e);
const CLOSE_RED: Color32 = Color32::from_rgb(0xe6, 0x43, 0x43);
const ACCENT: Color32 = Color32::from_rgb(215, 118, 85);
const SUCCESS: Color32 = Color32::from_rgb(0x3f, 0xb9, 0x50);
const TOAST_BG: Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22);
// Update banner (`.update` in the mockup).
const UPDATE_BLUE: Color32 = Color32::from_rgb(0x2f, 0x7b, 0xf5);
const UPDATE_BG: Color32 = Color32::from_rgb(0x14, 0x1c, 0x2a);
const UPDATE_TEXT: Color32 = Color32::from_rgb(0x71, 0xa7, 0xff);

const FONT: f32 = 10.0;
const TITLE_FONT: f32 = 12.5;
const WINDOW_W: f32 = 400.0;
const ROW_H: f32 = 22.0;
const CONTROL_W: f32 = 60.0;
const SELECT_W: f32 = 120.0;
const TITLE_H: f32 = 36.0;
const LOGO_PX: f32 = 14.0;
const BOLD: &str = "bold";

// ----- Text ---------------------------------------------------------------------

/// (key, English, Thai)
const STRINGS: &[(&str, &str, &str)] = &[
    ("subtitle", "Show Usage in Taskbar", "Show Usage in Taskbar"),
    ("general", "General", "ทั่วไป"),
    ("frequency", "Update Frequency", "ความถี่ในการอัปเดต"),
    ("minutes", "(minutes)", "(นาที)"),
    ("refresh", "Refresh", "รีเฟรช"),
    ("refreshing", "...", "..."),
    ("refreshed", "Done", "เสร็จ"),
    ("startWithWindows", "Start with Windows", "เปิดพร้อม Windows"),
    ("language", "Language", "ภาษา"),
    ("provider", "Provider", "ผู้ให้บริการ"),
    ("appearance", "Appearance", "การแสดงผล"),
    ("display", "Show in Display", "แสดงบนจอ"),
    ("displayN", "Display", "จอ"),
    ("primary", "(primary)", "(หลัก)"),
    ("showIcons", "Show Icons", "แสดงไอคอน"),
    ("iconStyle", "Icon Style", "รูปแบบไอคอน"),
    ("styleLogo", "Logo", "โลโก้"),
    ("styleTile", "Tile", "กรอบ"),
    ("fontSize", "Font Size", "ขนาดตัวอักษร"),
    ("iconSize", "Icon Size", "ขนาดไอคอน"),
    ("iconRadius", "Icon Border Radius", "ความโค้งมุมไอคอน"),
    ("gapAfterIcon", "Gap After Icon", "ระยะหลังไอคอน"),
    ("gapInRow", "Gap In Row", "ระยะในแถว"),
    ("barWidth", "Bar Width", "ความกว้างแถบ"),
    ("barHeight", "Bar Height", "ความสูงแถบ"),
    ("restore", "Restore", "รีเซ็ต"),
    ("apply", "Apply", "ใช้งาน"),
    ("on", "On", "เปิด"),
    ("off", "Off", "ปิด"),
    ("saved", "Saved", "บันทึกแล้ว"),
    ("applied", "Appearance applied", "ใช้การแสดงผลใหม่แล้ว"),
    ("restored", "Defaults restored, press Apply to keep them", "คืนค่าเริ่มต้นแล้ว กด ใช้งาน เพื่อบันทึก"),
    ("lastProvider", "At least one provider must stay on", "ต้องเปิดผู้ให้บริการไว้อย่างน้อย 1 ราย"),
    ("usageUpdated", "Usage refresh requested", "สั่งอัปเดตการใช้งานแล้ว"),
    ("resetColors", "Reset Colors", "สีเริ่มต้น"),
    ("colorsReset", "Brand colours restored", "คืนสีประจำแบรนด์แล้ว"),
    ("hintClaude", "Sign in with the Claude Code CLI (claude)", "ล็อกอินด้วย Claude Code CLI (claude)"),
    ("hintCodex", "Sign in with the Codex CLI (codex login)", "ล็อกอินด้วย Codex CLI (codex login)"),
    ("hintAntigravity", "Sign in to Antigravity; open it again if the login expires", "ล็อกอิน Antigravity ถ้าหมดอายุให้เปิด Antigravity อีกครั้ง"),
    ("hintOpencode", r"Set OPENCODE_GO_WORKSPACE_ID and OPENCODE_GO_AUTH_COOKIE, or %APPDATA%\opencode-go\config.json", r"ตั้งค่า OPENCODE_GO_WORKSPACE_ID และ OPENCODE_GO_AUTH_COOKIE หรือไฟล์ %APPDATA%\opencode-go\config.json"),
    ("hintCursor", "Sign in to the Cursor editor", "ล็อกอินในโปรแกรม Cursor"),
    ("hintGrok", "Sign in with the Grok CLI (grok login)", "ล็อกอินด้วย Grok CLI (grok login)"),
    ("hintCopilot", "Sign in with gh auth login or the Copilot CLI", "ล็อกอินด้วย gh auth login หรือ Copilot CLI"),
    ("unsavedClose", "Unsaved appearance changes. Close again to discard", "มีการแสดงผลที่ยังไม่บันทึก กดปิดอีกครั้งเพื่อทิ้ง"),
    ("minimize", "Minimize", "ย่อ"),
    ("close", "Close", "ปิด"),
    ("checkUpdates", "Check for Updates", "ตรวจหาอัปเดต"),
    ("update", "Update", "อัปเดต"),
    ("updateAvailable", "Version {version} is available.", "มีเวอร์ชัน {version} ให้อัปเดตแล้ว"),
    ("openingRelease", "Opening the download page", "กำลังเปิดหน้าดาวน์โหลด"),
    ("updatingWinget", "Closing WinUsage to update with winget", "กำลังปิด WinUsage เพื่ออัปเดตผ่าน winget"),
    ("unsavedUpdate", "Unsaved appearance changes. Save or discard them before updating", "มีการแสดงผลที่ยังไม่บันทึก บันทึกหรือยกเลิกก่อนอัปเดต"),
    ("version", "Version", "เวอร์ชัน"),
    ("github", "GitHub", "GitHub"),
    ("openingGithub", "Opening the project page", "กำลังเปิดหน้าโปรเจกต์"),
];

/// Tooltip key telling how each provider is signed in.
fn provider_hint(id: &str) -> &'static str {
    match id {
        "codex" => "hintCodex",
        "antigravity" => "hintAntigravity",
        "opencode" => "hintOpencode",
        "cursor" => "hintCursor",
        "grok" => "hintGrok",
        "copilot" => "hintCopilot",
        _ => "hintClaude",
    }
}

/// Text for `key` in `language` ("en" or "th").
fn tr(language: &str, key: &str) -> &'static str {
    STRINGS
        .iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, en, th)| if language == "th" { *th } else { *en })
        .unwrap_or("?")
}

// ----- State --------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum NumField {
    FontSize,
    IconSize,
    IconRadius,
    GapAfterIcon,
    GapInRow,
    BarWidth,
    BarHeight,
}

const NUM_FIELDS: [(NumField, &str); 7] = [
    (NumField::FontSize, "fontSize"),
    (NumField::IconSize, "iconSize"),
    (NumField::IconRadius, "iconRadius"),
    (NumField::GapAfterIcon, "gapAfterIcon"),
    (NumField::GapInRow, "gapInRow"),
    (NumField::BarWidth, "barWidth"),
    (NumField::BarHeight, "barHeight"),
];

impl NumField {
    fn get(self, a: &Appearance) -> u32 {
        match self {
            Self::FontSize => a.font_size,
            Self::IconSize => a.icon_size,
            Self::IconRadius => a.icon_radius,
            Self::GapAfterIcon => a.gap_after_icon,
            Self::GapInRow => a.gap_in_row,
            Self::BarWidth => a.bar_width,
            Self::BarHeight => a.bar_height,
        }
    }

    fn set(self, a: &mut Appearance, value: u32) {
        match self {
            Self::FontSize => a.font_size = value,
            Self::IconSize => a.icon_size = value,
            Self::IconRadius => a.icon_radius = value,
            Self::GapAfterIcon => a.gap_after_icon = value,
            Self::GapInRow => a.gap_in_row = value,
            Self::BarWidth => a.bar_width = value,
            Self::BarHeight => a.bar_height = value,
        }
    }

    fn limits(self) -> (u32, u32) {
        match self {
            Self::FontSize => limits::FONT_SIZE,
            Self::IconSize => limits::ICON_SIZE,
            Self::IconRadius => limits::ICON_RADIUS,
            Self::GapAfterIcon => limits::GAP_AFTER_ICON,
            Self::GapInRow => limits::GAP_IN_ROW,
            Self::BarWidth => limits::BAR_WIDTH,
            Self::BarHeight => limits::BAR_HEIGHT,
        }
    }
}

struct Status {
    key: &'static str,
    warn: bool,
    at: Instant,
}

struct SettingsApp {
    /// What is on disk.
    saved: Settings,
    /// Appearance edits waiting for Apply (Show in Display included).
    draft: Appearance,
    draft_monitor: Option<String>,
    /// Text in the number fields (Appearance fields in NUM_FIELDS order).
    num_text: [String; 7],
    freq_text: String,
    start_with_windows: bool,
    /// Taskbars: (device, display number, primary).
    displays: Vec<(String, String, bool)>,
    logos: Vec<TextureHandle>,
    logo_ppp: f32,
    status: Option<Status>,
    shake: Option<Instant>,
    shake_provider: Option<&'static str>,
    refresh_clicked: Option<Instant>,
    file_mtime: Option<SystemTime>,
    close_armed: bool,
    window_styled: bool,
    /// Last height requested from the OS (avoids resize loops).
    fitted_height: Option<f32>,
    /// Newer release found by the widget's update check (banner).
    update: Option<Release>,
    update_mtime: Option<SystemTime>,
}

fn number_text(a: &Appearance) -> [String; 7] {
    NUM_FIELDS.map(|(field, _)| field.get(a).to_string())
}

fn list_displays() -> Vec<(String, String, bool)> {
    taskbar::taskbars()
        .into_iter()
        .map(|bar| {
            let number = bar.monitor.device.trim_start_matches(r"\\.\DISPLAY").to_string();
            (bar.monitor.device.clone(), number, bar.monitor.primary)
        })
        .collect()
}

impl SettingsApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_style(&cc.egui_ctx);
        let saved = Settings::load();
        let mut app = Self {
            draft: saved.appearance.clone(),
            draft_monitor: saved.monitor_device.clone(),
            num_text: number_text(&saved.appearance),
            freq_text: (saved.poll_interval_ms / 60_000).to_string(),
            start_with_windows: system::start_with_windows(),
            displays: list_displays(),
            logos: Vec::new(),
            logo_ppp: 0.0,
            status: None,
            shake: None,
            shake_provider: None,
            refresh_clicked: None,
            file_mtime: settings::modified(),
            close_armed: false,
            window_styled: false,
            fitted_height: None,
            update: update::pending(&saved),
            update_mtime: update::State::modified(),
            saved,
        };
        app.ensure_logos(&cc.egui_ctx);
        app
    }

    fn t(&self, key: &str) -> &'static str {
        tr(&self.saved.language, key)
    }

    fn show_status(&mut self, key: &'static str, warn: bool) {
        self.status = Some(Status { key, warn, at: Instant::now() });
    }

    /// Save, remember our own write, and tell the widget.
    fn save(&mut self) {
        self.saved.save();
        self.file_mtime = settings::modified();
        ipc::notify_widget(Notice::SettingsChanged);
    }

    fn dirty(&self) -> bool {
        self.draft != self.saved.appearance || self.draft_monitor != self.saved.monitor_device
    }

    /// Pick up saves made by the widget process (tray menu, update check).
    fn reload_if_changed(&mut self) {
        let update_mtime = update::State::modified();
        if update_mtime != self.update_mtime {
            self.update_mtime = update_mtime;
            self.update = update::pending(&self.saved);
        }
        let mtime = settings::modified();
        if mtime == self.file_mtime {
            return;
        }
        self.file_mtime = mtime;
        let had_edits = self.dirty();
        self.saved = Settings::load();
        self.freq_text = (self.saved.poll_interval_ms / 60_000).to_string();
        self.start_with_windows = system::start_with_windows();
        self.update = update::pending(&self.saved);
        if !had_edits {
            self.draft = self.saved.appearance.clone();
            self.draft_monitor = self.saved.monitor_device.clone();
            self.num_text = number_text(&self.draft);
        }
    }

    /// Logo textures: white shapes with alpha, tinted when drawn. Rebuilt at
    /// the exact pixel size whenever the display scale changes.
    fn ensure_logos(&mut self, ctx: &egui::Context) {
        let ppp = ctx.pixels_per_point();
        if !self.logos.is_empty() && (ppp - self.logo_ppp).abs() < 0.01 {
            return;
        }
        let side = (LOGO_PX * ppp).round().max(1.0) as u32;
        self.logos = PROVIDERS
            .iter()
            .map(|p| {
                let mask = image::GrayImage::from_raw(LOGO_MASK_SIZE, LOGO_MASK_SIZE, p.logo.to_vec())
                    .unwrap_or_else(|| image::GrayImage::new(1, 1));
                let small = image::imageops::resize(&mask, side, side, image::imageops::FilterType::Lanczos3);
                let rgba: Vec<u8> = small.as_raw().iter().flat_map(|&a| [255, 255, 255, a]).collect();
                let image = egui::ColorImage::from_rgba_unmultiplied([side as usize, side as usize], &rgba);
                ctx.load_texture(format!("logo-{}", p.id), image, TextureOptions::LINEAR)
            })
            .collect();
        self.logo_ppp = ppp;
    }

    fn style_native_window(&mut self, frame: &eframe::Frame) {
        if self.window_styled {
            return;
        }
        self.window_styled = true;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = frame.window_handle() else { return };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else { return };
        let hwnd = windows::Win32::Foundation::HWND(win32.hwnd.get() as *mut _);
        system::round_window_corners(hwnd, [0x33, 0x34, 0x36]);
    }

    // ----- Title bar ------------------------------------------------------------

    fn title_bar(&mut self, ui: &mut Ui) {
        let (rect, drag) = ui.allocate_exact_size(vec2(ui.available_width(), TITLE_H), Sense::click_and_drag());
        let painter = ui.painter().clone();
        painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, LINE));

        // "WINUSAGE" | subtitle
        let title_galley = painter.layout_no_wrap(
            "WINUSAGE".into(),
            FontId::new(TITLE_FONT, FontFamily::Name(BOLD.into())),
            Color32::WHITE,
        );
        let title_x = rect.left() + 12.5;
        painter.galley(Pos2::new(title_x, rect.center().y - title_galley.size().y / 2.0), title_galley.clone(), Color32::WHITE);
        let divider_x = title_x + title_galley.size().x + 12.5;
        painter.line_segment([Pos2::new(divider_x, rect.top()), Pos2::new(divider_x, rect.bottom())], Stroke::new(1.0, LINE));
        painter.text(
            Pos2::new(divider_x + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            self.t("subtitle"),
            FontId::proportional(FONT),
            MUTED,
        );

        // Window buttons (36 x 36 each), right aligned. No maximize: the
        // window has a fixed width and fits its height to the content.
        let buttons = [("minimize", false), ("close", true)];
        let first_x = rect.right() - TITLE_H * buttons.len() as f32;
        painter.line_segment([Pos2::new(first_x, rect.top()), Pos2::new(first_x, rect.bottom())], Stroke::new(1.0, LINE));
        for (i, (key, red)) in buttons.into_iter().enumerate() {
            let button = Rect::from_min_size(Pos2::new(first_x + TITLE_H * i as f32, rect.top()), Vec2::splat(TITLE_H));
            let label = self.t(key);
            let response = ui
                .interact(button, egui::Id::unique(("win", key)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(label);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
            if response.hovered() {
                painter.rect_filled(button, 0, if red { CLOSE_RED } else { HOVER_BG });
            }
            let c = button.center();
            let s = 5.0;
            let stroke = Stroke::new(1.2, Color32::WHITE);
            match key {
                "minimize" => {
                    painter.line_segment([c - vec2(s, 0.0), c + vec2(s, 0.0)], stroke);
                }
                _ => {
                    painter.line_segment([c - vec2(s, s), c + vec2(s, s)], stroke);
                    painter.line_segment([c + vec2(-s, s), c + vec2(s, -s)], stroke);
                }
            }
            if response.clicked() {
                match key {
                    "minimize" => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                    _ => self.request_close(ui.ctx()),
                }
            }
        }

        let over_buttons = drag.interact_pointer_pos().is_some_and(|p| p.x >= first_x);
        if drag.drag_started() && !over_buttons {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }

    /// Floating toast at the bottom of the window: icon + message, fades in,
    /// stays ~2.5 s, fades out. Green check for success, orange "!" for warnings.
    fn toast(&mut self, ctx: &egui::Context) {
        const FADE_IN: f32 = 0.15;
        const SHOW: f32 = 2.6;
        const FADE_OUT: f32 = 0.35;
        let Some(status) = &self.status else { return };
        let age = status.at.elapsed().as_secs_f32();
        if age > SHOW + FADE_OUT {
            self.status = None;
            return;
        }
        ctx.request_repaint();
        let alpha = if age < FADE_IN {
            age / FADE_IN
        } else if age > SHOW {
            1.0 - (age - SHOW) / FADE_OUT
        } else {
            1.0
        }
        .clamp(0.0, 1.0);
        let rise = (1.0 - alpha) * 6.0;
        let accent = if status.warn { ACCENT } else { SUCCESS };
        let text = self.t(status.key);

        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -14.0 + rise))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(TOAST_BG.gamma_multiply(alpha))
                    .stroke(Stroke::new(1.0, accent.gamma_multiply(alpha)))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (icon, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            let painter = ui.painter();
                            painter.circle_filled(icon.center(), 7.0, accent.gamma_multiply(alpha));
                            let c = icon.center();
                            let mark = Stroke::new(1.6, TOAST_BG.gamma_multiply(alpha));
                            if status.warn {
                                painter.line_segment([c - vec2(0.0, 3.5), c + vec2(0.0, 1.0)], mark);
                                painter.circle_filled(c + vec2(0.0, 3.5), 0.9, TOAST_BG.gamma_multiply(alpha));
                            } else {
                                painter.line_segment([c + vec2(-3.5, 0.2), c + vec2(-1.0, 2.8)], mark);
                                painter.line_segment([c + vec2(-1.0, 2.8), c + vec2(3.6, -2.4)], mark);
                            }
                            ui.label(RichText::new(text).color(Color32::WHITE.gamma_multiply(alpha)));
                        });
                    });
            });
    }

    /// Fixed width; height follows the content, up to the screen height
    /// (the content scrolls beyond that).
    fn fit_height(&mut self, ctx: &egui::Context, wanted: f32) {
        let screen = ctx.input(|i| i.viewport().monitor_size).map_or(900.0, |s| s.y - 80.0);
        let height = wanted.ceil().clamp(200.0, screen.max(200.0));
        if self.fitted_height.is_none_or(|h| (h - height).abs() > 0.5) {
            self.fitted_height = Some(height);
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(WINDOW_W, height)));
        }
    }

    fn request_close(&mut self, ctx: &egui::Context) {
        if self.dirty() && !self.close_armed {
            self.close_armed = true;
            self.show_status("unsavedClose", true);
        } else {
            self.close_armed = true; // lets the close_requested check pass
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    // ----- Groups ---------------------------------------------------------------

    /// Blue box above General when a newer release exists: text on the left,
    /// "Update" (opens the release page) on the right.
    fn update_banner(&mut self, ui: &mut Ui) {
        let Some(release) = self.update.clone() else { return };
        let text = self.t("updateAvailable").replace("{version}", &release.version);
        let label = self.t("update");
        let mut clicked = false;
        egui::Frame::new()
            .fill(UPDATE_BG)
            .stroke(Stroke::new(1.0, UPDATE_BLUE))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                option_row(ui, |ui| {
                    ui.label(RichText::new(text).color(UPDATE_TEXT));
                }, |ui| {
                    let (rect, response) = ui.allocate_exact_size(vec2(CONTROL_W, ROW_H), Sense::click());
                    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
                    let (fill, fg) = if response.hovered() {
                        (Color32::WHITE, Color32::BLACK)
                    } else {
                        (UPDATE_BLUE, Color32::WHITE)
                    };
                    ui.painter().rect_filled(rect, 0, fill);
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(FONT), fg);
                    clicked = response.on_hover_cursor(CursorIcon::PointingHand).clicked();
                });
            });
        if clicked {
            self.update_now(ui.ctx(), &release);
        }
    }

    /// The banner's Update. A WinGet install hands the update to the widget
    /// process (or starts the winget helper itself when no widget runs) and
    /// closes this window, so winget can replace the exe. Otherwise, or when
    /// that fails, open the release page.
    fn update_now(&mut self, ctx: &egui::Context, release: &Release) {
        let Some(exe) = crate::winget::installed_exe() else {
            system::open_url(&release.url);
            self.show_status("openingRelease", false);
            return;
        };
        if self.dirty() {
            self.show_status("unsavedUpdate", true);
        } else if ipc::notify_widget(Notice::StartUpdate) || crate::winget::start_upgrade(&exe) {
            self.show_status("updatingWinget", false);
            self.close_armed = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else {
            system::open_url(&release.url);
            self.show_status("openingRelease", false);
        }
    }

    fn general(&mut self, ui: &mut Ui) {
        let lang = self.saved.language.clone();
        let t = |key: &str| tr(&lang, key);
        group(ui, t("general"), |ui| {
            // Update Frequency (minutes)   [Refresh] [  5 ]
            option_row(ui, |ui| {
                ui.label(RichText::new(t("frequency")).color(Color32::WHITE));
                ui.label(RichText::new(t("minutes")).color(MUTED));
            }, |ui| {
                let (min, max) = (settings::MIN_POLL_MINUTES as u32, settings::MAX_POLL_MINUTES as u32);
                let saved_min = (self.saved.poll_interval_ms / 60_000) as u32;
                match number_field(ui, "freq", &mut self.freq_text, false, (min, max)) {
                    NumberEvent::Committed(value) if value != saved_min => {
                        self.saved.poll_interval_ms = u64::from(value) * 60_000;
                        self.save();
                        self.show_status("saved", false);
                    }
                    _ => {}
                }
                ui.add_space(10.0);
                let busy = self.refresh_clicked.filter(|at| at.elapsed() < Duration::from_millis(1800));
                let label = match busy {
                    Some(at) if at.elapsed() < Duration::from_millis(900) => t("refreshing"),
                    Some(_) => t("refreshed"),
                    None => t("refresh"),
                };
                if flat_button(ui, label, CONTROL_W, busy.is_none()).clicked() {
                    self.refresh_clicked = Some(Instant::now());
                    ipc::notify_widget(Notice::RefreshNow);
                    self.show_status("usageUpdated", false);
                }
            });

            option_row(ui, |ui| {
                ui.label(RichText::new(t("startWithWindows")).color(Color32::WHITE));
            }, |ui| {
                if let Some(on) = toggle_pair(ui, "startup", t("off"), t("on"), self.start_with_windows, true, 0.0) {
                    system::set_start_with_windows(on);
                    self.start_with_windows = system::start_with_windows();
                    self.show_status("saved", false);
                }
            });

            option_row(ui, |ui| {
                ui.label(RichText::new(t("language")).color(Color32::WHITE));
            }, |ui| {
                let mut language = self.saved.language.clone();
                select(ui, "language", if language == "th" { "ภาษาไทย" } else { "English" }, |ui| {
                    ui.selectable_value(&mut language, "en".to_string(), "English");
                    ui.selectable_value(&mut language, "th".to_string(), "ภาษาไทย");
                });
                if language != self.saved.language {
                    self.saved.language = language;
                    self.save();
                    self.show_status("saved", false);
                }
            });

            // Only builds that know their GitHub repository can check.
            if update::repo().is_some() {
                option_row(ui, |ui| {
                    ui.label(RichText::new(t("checkUpdates")).color(Color32::WHITE));
                }, |ui| {
                    let on = self.saved.check_updates;
                    if let Some(choice) = toggle_pair(ui, "checkUpdates", t("off"), t("on"), on, true, 0.0)
                        && choice != on
                    {
                        self.saved.check_updates = choice;
                        self.save();
                        self.update = update::pending(&self.saved);
                        self.show_status("saved", false);
                    }
                });
            }
        });
    }

    fn providers(&mut self, ui: &mut Ui) {
        let lang = self.saved.language.clone();
        let t = |key: &str| tr(&lang, key);
        let shake = self
            .shake
            .map(|t| t.elapsed().as_secs_f32())
            .filter(|s| *s < 0.3)
            .map(|s| (s / 0.3 * std::f32::consts::TAU * 2.0).sin() * 4.0)
            .unwrap_or(0.0);
        if shake != 0.0 {
            ui.ctx().request_repaint();
        }
        group(ui, t("provider"), |ui| {
            for (index, provider) in PROVIDERS.iter().enumerate() {
                let enabled = self.saved.is_enabled(provider.id);
                let color = self.saved.color(provider.id);
                let texture = self.logos.get(index).cloned();
                let row = option_row(ui, |ui| {
                    let alpha = if enabled { 1.0 } else { 0.35 };
                    let tint = Color32::from_rgb(color[0], color[1], color[2]).gamma_multiply(alpha);
                    if let Some(texture) = &texture {
                        ui.add(
                            egui::Image::from_texture(egui::load::SizedTexture::from_handle(texture))
                                .fit_to_exact_size(Vec2::splat(LOGO_PX))
                                .tint(tint),
                        );
                    }
                    ui.add_space(5.0 - ui.spacing().item_spacing.x);
                    ui.label(RichText::new(provider.name).color(Color32::WHITE.gamma_multiply(alpha)));
                    ui.label(RichText::new(format!("({})", provider.company)).color(MUTED.gamma_multiply(alpha)));
                }, |ui| {
                    let offset = if self.shake_provider == Some(provider.id) { shake } else { 0.0 };
                    if let Some(on) = toggle_pair(ui, ("provider", provider.id), t("off"), t("on"), enabled, true, offset) {
                        let others_on = PROVIDERS.iter().any(|p| p.id != provider.id && self.saved.is_enabled(p.id));
                        if !on && !others_on {
                            // Something must stay on the taskbar.
                            self.shake = Some(Instant::now());
                            self.shake_provider = Some(provider.id);
                            self.show_status("lastProvider", true);
                        } else if on != enabled {
                            self.saved.providers.insert(provider.id.to_string(), on);
                            self.save();
                            self.show_status("saved", false);
                        }
                    }
                    ui.add_space(7.5);
                    let mut rgb = color;
                    let picked = ui
                        .scope(|ui| {
                            ui.spacing_mut().interact_size = Vec2::splat(ROW_H);
                            egui::widgets::color_picker::color_edit_button_srgb(ui, &mut rgb)
                        })
                        .inner;
                    if picked.changed() && rgb != color {
                        self.saved.set_color(provider.id, rgb);
                        self.save();
                    }
                });
                row.on_hover_text(t(provider_hint(provider.id)));
            }
            option_row(ui, |_| {}, |ui| {
                if flat_button(ui, t("resetColors"), SELECT_W, true).clicked() {
                    self.saved.colors.clear();
                    self.save();
                    self.show_status("colorsReset", false);
                }
            });
        });
    }

    fn appearance(&mut self, ui: &mut Ui) {
        let lang = self.saved.language.clone();
        let t = |key: &str| tr(&lang, key);
        group(ui, t("appearance"), |ui| {
            option_row(ui, |ui| {
                ui.label(RichText::new(t("display")).color(Color32::WHITE));
            }, |ui| {
                let current = self
                    .draft_monitor
                    .as_deref()
                    .and_then(|d| self.displays.iter().find(|(dev, _, _)| dev.eq_ignore_ascii_case(d)))
                    .or_else(|| self.displays.iter().find(|(_, _, primary)| *primary))
                    .map(|(dev, _, _)| dev.clone());
                let label_of = |(_, number, primary): &(String, String, bool)| {
                    let mut text = format!("{} {number}", t("displayN"));
                    if *primary {
                        text.push(' ');
                        text.push_str(t("primary"));
                    }
                    text
                };
                let selected_text = current
                    .as_deref()
                    .and_then(|d| self.displays.iter().find(|(dev, _, _)| dev == d))
                    .map(label_of)
                    .unwrap_or_default();
                let mut choice = current.clone();
                let options: Vec<(String, String)> =
                    self.displays.iter().map(|d| (d.0.clone(), label_of(d))).collect();
                select(ui, "display", &selected_text, |ui| {
                    for (device, label) in &options {
                        ui.selectable_value(&mut choice, Some(device.clone()), label);
                    }
                });
                if choice != current {
                    self.draft_monitor = choice;
                }
            });

            option_row(ui, |ui| {
                ui.label(RichText::new(t("showIcons")).color(Color32::WHITE));
            }, |ui| {
                if let Some(on) = toggle_pair(ui, "showIcons", t("off"), t("on"), self.draft.show_icon, true, 0.0) {
                    self.draft.show_icon = on;
                }
            });

            option_row(ui, |ui| {
                ui.label(RichText::new(t("iconStyle")).color(Color32::WHITE));
            }, |ui| {
                let tile = self.draft.icon_style == IconStyle::Tile;
                if let Some(t) = toggle_pair(ui, "iconStyle", t("styleLogo"), t("styleTile"), tile, true, 0.0) {
                    self.draft.icon_style = if t { IconStyle::Tile } else { IconStyle::Logo };
                }
            });

            for (i, (field, key)) in NUM_FIELDS.into_iter().enumerate() {
                option_row(ui, |ui| {
                    ui.label(RichText::new(t(key)).color(Color32::WHITE));
                }, |ui| {
                    let changed = field.get(&self.draft) != field.get(&self.saved.appearance);
                    match number_field(ui, key, &mut self.num_text[i], changed, field.limits()) {
                        NumberEvent::Edited(value) | NumberEvent::Committed(value) => {
                            field.set(&mut self.draft, value);
                        }
                        NumberEvent::None => {}
                    }
                });
            }

            option_row(ui, |_| {}, |ui| {
                if flat_button(ui, t("apply"), CONTROL_W, self.dirty()).clicked() {
                    self.draft = self.draft.clone().clamped();
                    self.num_text = number_text(&self.draft);
                    self.saved.appearance = self.draft.clone();
                    self.saved.monitor_device = self.draft_monitor.clone();
                    self.save();
                    self.close_armed = false;
                    self.show_status("applied", false);
                }
                ui.add_space(10.0);
                if flat_button(ui, t("restore"), CONTROL_W, true).clicked() {
                    self.draft = Appearance::default();
                    self.draft_monitor = None;
                    self.num_text = number_text(&self.draft);
                    self.show_status(if self.dirty() { "restored" } else { "applied" }, false);
                }
            });
        });
    }

    /// Last line, under the groups: the running version on the left and, when
    /// this build knows its GitHub repository, a link to the project page.
    fn footer(&mut self, ui: &mut Ui) {
        let version = format!("WinUsage {} {}", self.t("version"), update::CURRENT);
        let link = update::repo().map(|repo| format!("https://github.com/{repo}"));
        let label = self.t("github");
        let mut clicked = false;
        // Same inset as the labels inside the group boxes (border + margin).
        egui::Frame::new().inner_margin(Margin::symmetric(11, 0)).show(ui, |ui| {
            option_row(ui, |ui| {
                ui.label(RichText::new(version).color(MUTED));
            }, |ui| {
                let Some(url) = &link else { return };
                let font = FontId::proportional(FONT);
                let size = ui.painter().layout_no_wrap(label.to_string(), font.clone(), MUTED).size();
                let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                response.widget_info(|| WidgetInfo::labeled(Role::Link, true, label));
                let color = if response.hovered() { Color32::WHITE } else { MUTED };
                let painter = ui.painter();
                painter.text(rect.left_center(), Align2::LEFT_CENTER, label, font, color);
                if response.hovered() {
                    painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, color));
                }
                clicked = response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(url.trim_start_matches("https://"))
                    .clicked();
            });
        });
        if clicked && let Some(url) = &link {
            system::open_url(url);
            self.show_status("openingGithub", false);
        }
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.style_native_window(frame);
        self.reload_if_changed();
        let ctx = ui.ctx().clone();
        self.ensure_logos(&ctx);

        // Alt+F4 / taskbar close: same unsaved-changes guard as the X button.
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() && !self.close_armed {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close_armed = true;
            self.show_status("unsavedClose", true);
        }

        ui.spacing_mut().item_spacing = Vec2::ZERO;
        self.title_bar(ui);
        let scroll = egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 10.0);
                self.update_banner(ui);
                self.general(ui);
                self.providers(ui);
                self.appearance(ui);
                self.footer(ui);
            });
        });
        self.fit_height(&ctx, TITLE_H + scroll.content_size.y);
        self.toast(&ctx);
        // Notice saves from the tray menu, and let status/refresh labels expire.
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

// ----- Widgets ------------------------------------------------------------------

/// Bordered box with a grey header (`.group` in the mockup).
fn group(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .stroke(Stroke::new(1.0, LINE))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(4.0, 7.5);
            ui.label(RichText::new(title).color(HEADER).family(FontFamily::Name(BOLD.into())));
            body(ui);
        });
}

/// One 22 px row: label(s) on the left, controls on the right. The right
/// closure lays out right-to-left (add the right-most control first).
fn option_row(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) -> Response {
    ui.horizontal(|ui| {
        ui.set_height(ROW_H);
        left(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            right(ui);
        });
    })
    .response
}

/// Flat button: border at rest, white with black text on hover / when on.
fn paint_button(ui: &Ui, rect: Rect, text: &str, filled: bool, enabled: bool) {
    let alpha = if enabled { 1.0 } else { 0.4 };
    let (fill, stroke, fg) = if filled {
        (Color32::WHITE, Color32::WHITE, Color32::BLACK)
    } else {
        (Color32::TRANSPARENT, LINE, Color32::WHITE)
    };
    let painter = ui.painter();
    painter.rect(rect, 0, fill.gamma_multiply(alpha), Stroke::new(1.0, stroke.gamma_multiply(alpha)), StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(FONT), fg.gamma_multiply(alpha));
}

fn flat_button(ui: &mut Ui, text: &str, width: f32, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_H), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    paint_button(ui, rect, text, enabled && response.hovered(), enabled);
    if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// Off | On pair. `right_on` = the right button is selected. Returns the new
/// choice (true = right) when a button is clicked.
fn toggle_pair(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    left: &str,
    right: &str,
    right_on: bool,
    enabled: bool,
    offset_x: f32,
) -> Option<bool> {
    let (rect, _) = ui.allocate_exact_size(vec2(CONTROL_W * 2.0, ROW_H), Sense::hover());
    let rect = rect.translate(vec2(offset_x, 0.0));
    let halves = [
        Rect::from_min_size(rect.min, vec2(CONTROL_W, ROW_H)),
        Rect::from_min_size(rect.min + vec2(CONTROL_W, 0.0), vec2(CONTROL_W, ROW_H)),
    ];
    let id = egui::Id::unique(id);
    let mut clicked = None;
    for (i, (half, text)) in halves.into_iter().zip([left, right]).enumerate() {
        let selected = (i == 1) == right_on;
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let response = ui.interact(half, id.with(i), sense);
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, selected, text));
        paint_button(ui, half, text, selected || (enabled && response.hovered()), enabled);
        if enabled && response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            clicked = Some(i == 1);
        }
    }
    clicked
}

enum NumberEvent {
    None,
    /// Text parses to this number (not yet clamped).
    Edited(u32),
    /// Focus left / Enter: clamped value.
    Committed(u32),
}

/// 60 x 22 centred number input; orange border when `changed`. Up/Down keys
/// step by 1.
fn number_field(ui: &mut Ui, id: &str, text: &mut String, changed: bool, (min, max): (u32, u32)) -> NumberEvent {
    let (rect, _) = ui.allocate_exact_size(vec2(CONTROL_W, ROW_H), Sense::hover());
    ui.painter().rect_filled(rect, 0, Color32::BLACK);
    let edit = egui::TextEdit::singleline(text)
        .id_salt(id)
        .frame(egui::Frame::NONE)
        .font(FontId::proportional(FONT))
        .text_color(Color32::WHITE)
        .align(Align2::CENTER_CENTER)
        .char_limit(5);
    let response = ui.put(rect.shrink2(vec2(4.0, 2.0)), edit);
    let border = if response.has_focus() {
        Color32::WHITE
    } else if changed {
        ACCENT
    } else {
        LINE
    };
    ui.painter().rect_stroke(rect, 0, Stroke::new(1.0, border), StrokeKind::Inside);

    let mut event = NumberEvent::None;
    if response.has_focus() {
        let step = ui.input(|i| i32::from(i.key_pressed(Key::ArrowUp)) - i32::from(i.key_pressed(Key::ArrowDown)));
        if step != 0 {
            let current = text.trim().parse::<i64>().unwrap_or(i64::from(min));
            let next = (current + i64::from(step)).clamp(i64::from(min), i64::from(max)) as u32;
            *text = next.to_string();
            event = NumberEvent::Edited(next);
        }
    }
    if response.changed() {
        if let Ok(value) = text.trim().parse::<u32>() {
            event = NumberEvent::Edited(value);
        }
    }
    if response.lost_focus() {
        let value = text.trim().parse::<u32>().unwrap_or(min).clamp(min, max);
        *text = value.to_string();
        event = NumberEvent::Committed(value);
    }
    event
}

/// 120 x 22 dropdown with a thin border (no white hover, like `<select>`).
fn select(ui: &mut Ui, id: &str, selected_text: &str, options: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        let widgets = &mut ui.style_mut().visuals.widgets;
        for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
            state.weak_bg_fill = Color32::TRANSPARENT;
            state.bg_fill = Color32::TRANSPARENT;
            state.fg_stroke = Stroke::new(1.0, Color32::WHITE);
            state.corner_radius = CornerRadius::ZERO;
            state.expansion = 0.0;
        }
        widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::WHITE);
        widgets.active.bg_stroke = Stroke::new(1.0, Color32::WHITE);
        widgets.open.bg_stroke = Stroke::new(1.0, Color32::WHITE);
        ui.spacing_mut().interact_size.y = ROW_H;
        ui.spacing_mut().button_padding = vec2(6.0, 2.0);
        egui::ComboBox::from_id_salt(id)
            .width(SELECT_W)
            .height(240.0)
            .selected_text(RichText::new(selected_text).color(Color32::WHITE))
            .show_ui(ui, options);
    });
}

// ----- Setup --------------------------------------------------------------------

fn windows_font(file: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    std::fs::read(dir.join("Fonts").join(file)).ok()
}

/// Monospace everywhere, as in the mockup (`* { font-family: monospace }`):
/// Consolas, then Leelawadee UI / Tahoma for Thai.
fn configure_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    let mut regular = Vec::new();
    let mut bold = Vec::new();
    for (name, file, is_bold) in [
        ("consolas", "consola.ttf", false),
        ("leelawadee", "LeelawUI.ttf", false),
        ("tahoma", "tahoma.ttf", false),
        ("consolas-bold", "consolab.ttf", true),
        ("leelawadee-bold", "LeelaUIb.ttf", true),
        ("tahoma-bold", "tahomabd.ttf", true),
    ] {
        if let Some(bytes) = windows_font(file) {
            fonts.font_data.insert(name.into(), FontData::from_owned(bytes).into());
            if is_bold { bold.push(name.to_string()) } else { regular.push(name.to_string()) }
        }
    }
    bold.extend(regular.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, regular.clone());
    fonts.families.insert(FontFamily::Monospace, regular);
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = BG;
    visuals.extreme_bg_color = Color32::BLACK;
    visuals.window_stroke = Stroke::new(1.0, LINE);
    visuals.window_corner_radius = CornerRadius::ZERO;
    visuals.menu_corner_radius = CornerRadius::ZERO;
    visuals.selection.bg_fill = Color32::from_rgb(0x3a, 0x3b, 0x3e);
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.override_text_color = None;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    ctx.set_visuals_of(egui::Theme::Dark, visuals);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    for (text_style, size) in [
        (egui::TextStyle::Body, FONT),
        (egui::TextStyle::Button, FONT),
        (egui::TextStyle::Small, FONT - 1.0),
        (egui::TextStyle::Monospace, FONT),
        (egui::TextStyle::Heading, TITLE_FONT),
    ] {
        style.text_styles.insert(text_style, FontId::proportional(size));
    }
    style.interaction.selectable_labels = false;
    style.spacing.scroll.bar_width = 4.0;
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// The app icon matching the taskbar theme (its button sits on the taskbar).
fn window_icon() -> egui::IconData {
    let rgba: &[u8] = if system::taskbar_is_light() {
        include_bytes!(concat!(env!("OUT_DIR"), "/app-light-64.rgba"))
    } else {
        include_bytes!(concat!(env!("OUT_DIR"), "/app-dark-64.rgba"))
    };
    egui::IconData {
        rgba: rgba.to_vec(),
        width: 64,
        height: 64,
    }
}

/// Entry point for `--settings`.
pub fn run() -> i32 {
    // One settings window at a time: focus the open one instead.
    if ipc::focus_settings_window() {
        return 0;
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(ipc::SETTINGS_TITLE)
            .with_inner_size([WINDOW_W, 840.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_decorations(false)
            .with_icon(std::sync::Arc::new(window_icon())),
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };
    match eframe::run_native(
        "WinUsage.Settings",
        options,
        Box::new(|cc| Ok(Box::new(SettingsApp::new(cc)))),
    ) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::{Node, Toggled};

    /// Run one frame with accesskit on and return the nodes it reported.
    fn accessible_nodes(add: impl FnMut(&mut Ui)) -> Vec<Node> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut add = add;
        let mut output = ctx.run_ui(Default::default(), |ui| add(ui));
        output.textures_delta.clear(); // no renderer here
        output.platform_output.accesskit_update.map(|u| u.nodes.into_iter().map(|(_, n)| n).collect()).unwrap_or_default()
    }

    #[test]
    fn painted_buttons_have_names_for_screen_readers() {
        let nodes = accessible_nodes(|ui| {
            flat_button(ui, "Save", 60.0, true);
        });
        assert!(nodes.iter().any(|n| n.label() == Some("Save")), "flat_button has no accessible name");
    }

    #[test]
    fn toggle_pair_reports_which_side_is_on() {
        let nodes = accessible_nodes(|ui| {
            toggle_pair(ui, "test", "Off", "On", true, true, 0.0);
        });
        // egui reports a selected radio-style button as toggled ("checked").
        let state = |label| nodes.iter().find(|n| n.label() == Some(label)).and_then(Node::toggled);
        assert_eq!(state("On"), Some(Toggled::True));
        assert_eq!(state("Off"), Some(Toggled::False));
    }
}
