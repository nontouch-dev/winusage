//! The hover card: a small panel above the taskbar with one provider's full
//! numbers (exact reset times, last update, errors). Drawn with Direct2D in
//! the same style as the settings window, light or dark with the taskbar.

use std::time::SystemTime;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DCRenderTarget, ID2D1RenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_METRICS, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{HSTRING, Result, w};
use windows_numerics::Vector2;

use crate::providers::Provider;
use crate::render::{self, Frame, Renderer};
use crate::time::{format_duration_long, local_time, seconds_until, when_text};
use crate::usage::Usage;

// Logical px.
const PAD: f32 = 12.0;
const MIN_WIDTH: f32 = 250.0;
const LOGO: f32 = 16.0;
/// Narrowest label column and shortest bar.
const LABEL_COL: f32 = 30.0;
const BAR_W: f32 = 120.0;
const BAR_H: f32 = 6.0;
const RADIUS: f32 = 8.0;

type Rgba = (u8, u8, u8, f32);

struct Palette {
    bg: Rgba,
    border: Rgba,
    text: Rgba,
    muted: Rgba,
    track: Rgba,
    warn: Rgba,
}

const DARK: Palette = Palette {
    bg: (18, 19, 22, 0.97),
    border: (51, 52, 54, 1.0),
    text: (241, 241, 241, 1.0),
    muted: (241, 241, 241, 0.6),
    track: (241, 241, 241, 0.12),
    warn: (230, 160, 60, 1.0),
};

const LIGHT: Palette = Palette {
    bg: (249, 249, 249, 0.98),
    border: (208, 208, 208, 1.0),
    text: (28, 29, 31, 1.0),
    muted: (0, 0, 0, 0.6),
    track: (0, 0, 0, 0.1),
    warn: (176, 96, 10, 1.0),
};

/// What one card shows.
pub struct CardState<'a> {
    pub provider: &'static Provider,
    pub usage: Option<&'a Usage>,
    pub color: [u8; 3],
    pub dark: bool,
    pub now: SystemTime,
    /// Last successful poll.
    pub updated: Option<SystemTime>,
    /// Latest poll error, already worded for the user.
    pub error: Option<String>,
    pub thai: bool,
}

fn tr(thai: bool, en: &'static str, th: &'static str) -> &'static str {
    if thai { th } else { en }
}

/// "resets Thu 09:00 · in 2d 18h"
pub fn reset_line(at: SystemTime, now: SystemTime, thai: bool) -> String {
    let away = seconds_until(at, now);
    let when = match (local_time(at), local_time(now)) {
        (Some(at), Some(now)) => when_text(at, now, away, thai),
        _ => String::new(),
    };
    let duration = format_duration_long(away);
    if thai {
        format!("รีเซ็ต {when} · อีก {duration}")
    } else {
        format!("resets {when} · in {duration}")
    }
}

fn updated_line(updated: Option<SystemTime>, now: SystemTime, thai: bool) -> String {
    match updated.and_then(|u| now.duration_since(u).ok()) {
        Some(age) if age.as_secs() < 60 => tr(thai, "Updated just now", "อัปเดตเมื่อสักครู่").to_string(),
        Some(age) => {
            let ago = format_duration_long(age.as_secs());
            if thai { format!("อัปเดต {ago} ที่แล้ว") } else { format!("Updated {ago} ago") }
        }
        None => tr(thai, "Waiting for data\u{2026}", "กำลังโหลดข้อมูล\u{2026}").to_string(),
    }
}

impl Renderer {
    fn card_format(&self, size: f32, weight: DWRITE_FONT_WEIGHT) -> Result<IDWriteTextFormat> {
        // SAFETY: valid literals and a live factory. Thai falls back to a
        // system font automatically.
        unsafe {
            self.dwrite.CreateTextFormat(
                w!("Segoe UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )
        }
    }

    /// Text laid out within `max_width` (wraps): (layout, width, height).
    fn card_text(&self, text: &str, format: &IDWriteTextFormat, max_width: f32) -> Result<(IDWriteTextLayout, f32, f32)> {
        let wide = HSTRING::from(text);
        // SAFETY: `wide` outlives the call; metrics is a valid out pointer.
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide, format, max_width, 10_000.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((layout, m.widthIncludingTrailingWhitespace, m.height))
        }
    }

    pub fn render_card(&self, card: &CardState, scale: f32) -> Result<Frame> {
        let s = |v: f32| v * scale;
        let p = if card.dark { &DARK } else { &LIGHT };
        let title = self.card_format(s(12.5), DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let body = self.card_format(s(11.5), DWRITE_FONT_WEIGHT_NORMAL)?;
        let strong = self.card_format(s(11.5), DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let small = self.card_format(s(10.5), DWRITE_FONT_WEIGHT_NORMAL)?;
        let free = 10_000.0;

        // Measure.
        let name = self.card_text(card.provider.name, &title, free)?;
        let company_text = if card.provider.company == card.provider.name { String::new() } else { format!("({})", card.provider.company) };
        let company = self.card_text(&company_text, &small, free)?;
        let header_w = s(LOGO) + s(8.0) + name.1 + s(6.0) + company.1;

        struct Line {
            label: (IDWriteTextLayout, f32, f32),
            pct: (IDWriteTextLayout, f32, f32),
            percent: Option<f64>,
            reset: Option<(IDWriteTextLayout, f32, f32)>,
        }
        let mut lines = Vec::new();
        if card.usage.is_some() {
            for (label, window) in render::block_rows(card.provider, card.usage) {
                let pct_text = window.map_or("--%".into(), |w| format!("{:.0}%", w.percent.max(0.0)));
                let reset = window
                    .and_then(|w| w.resets_at)
                    .map(|at| self.card_text(&reset_line(at, card.now, card.thai), &small, free))
                    .transpose()?;
                lines.push(Line {
                    label: self.card_text(&label, &body, free)?,
                    pct: self.card_text(&pct_text, &strong, free)?,
                    percent: window.map(|w| w.percent),
                    reset,
                });
            }
        }
        let label_col = lines.iter().map(|l| l.label.1 + s(10.0)).fold(s(LABEL_COL), f32::max);
        let pct_w = lines.iter().map(|l| l.pct.1).fold(0.0, f32::max);
        let rows_w = label_col + s(BAR_W) + s(10.0) + pct_w;
        let reset_w = label_col + lines.iter().filter_map(|l| l.reset.as_ref()).map(|r| r.1).fold(0.0, f32::max);
        let width = (header_w.max(rows_w).max(reset_w).max(s(MIN_WIDTH) - 2.0 * s(PAD)) + 2.0 * s(PAD)).ceil();
        let inner = width - 2.0 * s(PAD);
        // The bar takes whatever the row has left, so percent sits at the right edge.
        let bar_w = inner - label_col - s(10.0) - pct_w;

        let footer_text = match (&card.error, card.usage.is_some()) {
            (Some(error), true) => {
                format!("{error} \u{2013} {}", tr(card.thai, "showing the last data", "แสดงข้อมูลล่าสุด"))
            }
            (Some(error), false) => error.clone(),
            (None, _) => updated_line(card.updated, card.now, card.thai),
        };
        let footer = self.card_text(&footer_text, &small, inner)?;

        let header_h = s(LOGO).max(name.2);
        let line_h = |l: &Line| l.pct.2.max(l.label.2) + l.reset.as_ref().map_or(0.0, |r| r.2 + s(2.0));
        let rows_h: f32 = lines.iter().map(|l| line_h(l) + s(8.0)).sum();
        let height = (s(PAD) + header_h + s(10.0) + rows_h + footer.2 + s(PAD)).ceil();
        let (width_px, height_px) = (width as i32, height as i32);

        let logo_px = (s(LOGO)).round() as u32;
        let logo = self.logo_pixels(card.provider, logo_px, card.color);

        render::with_dib(width_px, height_px, |dc, bits| {
            // SAFETY: the DC holds a live 32bpp DIB of exactly this size.
            unsafe {
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    usage: D2D1_RENDER_TARGET_USAGE_NONE,
                    minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
                };
                let target: ID2D1DCRenderTarget = self.d2d.CreateDCRenderTarget(&props)?;
                target.BindDC(dc, &RECT { left: 0, top: 0, right: width_px, bottom: height_px })?;
                let rt: &ID2D1RenderTarget = &target;
                rt.BeginDraw();
                rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
                let brush = |c: Rgba| -> Result<ID2D1SolidColorBrush> { rt.CreateSolidColorBrush(&render::color(c, 1.0), None) };
                let text_b = brush(p.text)?;
                let muted_b = brush(p.muted)?;
                let track_b = brush(p.track)?;
                let [r, g, b] = card.color;
                let fill_b = brush((r, g, b, 1.0))?;
                let warn_b = brush(p.warn)?;

                // Panel.
                let panel = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: 0.5, top: 0.5, right: width - 0.5, bottom: height - 0.5 },
                    radiusX: s(RADIUS),
                    radiusY: s(RADIUS),
                };
                rt.FillRoundedRectangle(&panel, &brush(p.bg)?);
                rt.DrawRoundedRectangle(&panel, &brush(p.border)?, 1.0, None);

                // Header: logo, name, company.
                let x0 = s(PAD);
                let mut y = s(PAD);
                let logo_top = y + (header_h - s(LOGO)) / 2.0;
                let bitmap = rt.CreateBitmap(
                    D2D_SIZE_U { width: logo_px, height: logo_px },
                    Some(logo.as_ptr().cast()),
                    logo_px * 4,
                    &D2D1_BITMAP_PROPERTIES {
                        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                        dpiX: 96.0,
                        dpiY: 96.0,
                    },
                )?;
                rt.DrawBitmap(
                    &bitmap,
                    Some(&D2D_RECT_F { left: x0, top: logo_top, right: x0 + s(LOGO), bottom: logo_top + s(LOGO) }),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
                let name_x = x0 + s(LOGO) + s(8.0);
                rt.DrawTextLayout(Vector2 { X: name_x, Y: y + (header_h - name.2) / 2.0 }, &name.0, &text_b, D2D1_DRAW_TEXT_OPTIONS_NONE);
                rt.DrawTextLayout(
                    Vector2 { X: name_x + name.1 + s(6.0), Y: y + (header_h - company.2) / 2.0 + s(1.0) },
                    &company.0,
                    &muted_b,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                y += header_h + s(10.0);

                // Rows: label, bar, percent; reset time underneath.
                for line in &lines {
                    let row_h = line.pct.2.max(line.label.2);
                    let cy = y + row_h / 2.0;
                    rt.DrawTextLayout(Vector2 { X: x0, Y: cy - line.label.2 / 2.0 }, &line.label.0, &muted_b, D2D1_DRAW_TEXT_OPTIONS_NONE);
                    let bar_x = x0 + label_col;
                    let bar_top = (cy - s(BAR_H) / 2.0).round();
                    let radius = s(BAR_H) / 2.0;
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: bar_x, top: bar_top, right: bar_x + bar_w, bottom: bar_top + s(BAR_H) },
                            radiusX: radius,
                            radiusY: radius,
                        },
                        &track_b,
                    );
                    if let Some(pct) = line.percent.filter(|p| *p > 0.0) {
                        let fill = (bar_w * (pct.min(100.0) as f32) / 100.0).max(1.0);
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bar_x, top: bar_top, right: bar_x + fill, bottom: bar_top + s(BAR_H) },
                                radiusX: radius.min(fill / 2.0),
                                radiusY: radius,
                            },
                            &fill_b,
                        );
                    }
                    rt.DrawTextLayout(
                        Vector2 { X: width - s(PAD) - line.pct.1, Y: cy - line.pct.2 / 2.0 },
                        &line.pct.0,
                        &text_b,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                    y += row_h;
                    if let Some(reset) = &line.reset {
                        y += s(2.0);
                        rt.DrawTextLayout(Vector2 { X: bar_x, Y: y }, &reset.0, &muted_b, D2D1_DRAW_TEXT_OPTIONS_NONE);
                        y += reset.2;
                    }
                    y += s(8.0);
                }

                // Footer: last update, or the error.
                let footer_brush = if card.error.is_some() { &warn_b } else { &muted_b };
                rt.DrawTextLayout(Vector2 { X: x0, Y: y }, &footer.0, footer_brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
                rt.EndDraw(None, None)?;
            }
            Ok(Frame { width: width_px, height: height_px, pixels: bits.to_vec(), hits: Vec::new() })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn updated_wording() {
        let now = SystemTime::now();
        assert_eq!(updated_line(Some(now - Duration::from_secs(5)), now, false), "Updated just now");
        assert_eq!(updated_line(Some(now - Duration::from_secs(150)), now, false), "Updated 2m ago");
        assert_eq!(updated_line(Some(now - Duration::from_secs(150)), now, true), "อัปเดต 2m ที่แล้ว");
        assert!(updated_line(None, now, false).starts_with("Waiting"));
    }

    #[test]
    fn reset_line_mentions_time_left() {
        let now = SystemTime::now();
        let line = reset_line(now + Duration::from_secs(2 * 3600 + 13 * 60 + 30), now, false);
        assert!(line.starts_with("resets ") && line.ends_with("in 2h 13m"), "{line}");
    }
}
