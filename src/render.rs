//! Draws the widget (icon + two usage rows) into premultiplied BGRA pixels with
//! Direct2D/DirectWrite, and presents them on a layered window.
//!
//! Layout follows `my-idea/index.html`: all sizes are logical pixels scaled by DPI.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::SystemTime;

use image::{GrayImage, RgbaImage};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_METRICS, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HDC,
    HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{HSTRING, Result, w};
use windows_numerics::Vector2;

use crate::providers::{LOGO_MASK_SIZE, Provider};
use crate::settings::{Appearance, IconStyle};
use crate::time::{format_duration_short, seconds_until};
use crate::usage::{LimitWindow, Usage};

/// Reserve room for the widest common value so the widget does not jitter.
const VALUE_WIDTH_SAMPLE: &str = "100% \u{2022} 9.5h";
/// In Tile style the logo fills this share of the tile (as in the mockup CSS).
const TILE_LOGO_SHARE: f32 = 0.62;
/// Space between provider blocks (the Show Case's 1.6rem), logical px.
const BLOCK_GAP: f32 = 16.0;
/// Narrowest layout `compact` can ask for (see `WidgetState::compact`).
pub const MAX_COMPACT: u8 = 3;

/// One provider's block: logo + one or two usage rows.
#[derive(Clone)]
pub struct Block<'a> {
    pub provider: &'static Provider,
    pub usage: Option<&'a Usage>,
    /// Data is old (last poll failed); draw dimmed.
    pub stale: bool,
    /// Provider colour for the logo and the bar fill.
    pub color: [u8; 3],
}

/// What to draw: the enabled providers left to right.
pub struct WidgetState<'a> {
    pub blocks: Vec<Block<'a>>,
    pub now: SystemTime,
    pub dark: bool,
    /// Sizes, gaps and icon style (logical px).
    pub look: &'a Appearance,
    /// How much to shrink when the taskbar has little room: 0 = full,
    /// 1 = no reset time, 2 = also half-length bars, 3 = logo and bars only.
    pub compact: u8,
}

/// White or near-black, whichever reads better on `color` (Tile style).
pub fn contrast_on([r, g, b]: [u8; 3]) -> [u8; 3] {
    let luminance = (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) / 255.0;
    if luminance > 0.6 { [0x1c, 0x1d, 0x1f] } else { [0xff, 0xff, 0xff] }
}

/// Top-down premultiplied BGRA pixels (`0xAARRGGBB`).
pub struct Frame {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
    /// Each provider block's horizontal extent in the frame: (id, left, right) px.
    pub hits: Vec<(&'static str, i32, i32)>,
}

type LogoKey = (&'static str, u32, [u8; 3]);

pub struct Renderer {
    pub(crate) d2d: ID2D1Factory,
    pub(crate) dwrite: IDWriteFactory,
    /// Tinted logos already resized, by (provider, size, colour).
    logo_cache: RefCell<HashMap<LogoKey, Vec<u32>>>,
}

pub(crate) fn color((r, g, b, a): (u8, u8, u8, f32), opacity: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: a * opacity,
    }
}

/// Colour an alpha mask: premultiplied BGRA (`0xAARRGGBB`) per mask byte.
fn tint_mask(mask: &[u8], [r, g, b]: [u8; 3]) -> Vec<u32> {
    mask.iter()
        .map(|&a| {
            let pm = |c: u8| (u32::from(c) * u32::from(a) + 127) / 255;
            (u32::from(a) << 24) | (pm(r) << 16) | (pm(g) << 8) | pm(b)
        })
        .collect()
}

/// `#rrggbb` (or `rrggbb`) to RGB.
pub fn parse_hex_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn row_text(window: Option<&LimitWindow>, now: SystemTime) -> String {
    row_value(window, now, true)
}

/// "39% • 2h", or just "39%" without the reset time.
pub fn row_value(window: Option<&LimitWindow>, now: SystemTime, with_time: bool) -> String {
    match window {
        Some(w) => {
            let pct = w.percent.round().max(0.0);
            match w.resets_at.filter(|_| with_time) {
                Some(at) => format!(
                    "{pct:.0}% \u{2022} {}",
                    format_duration_short(seconds_until(at, now))
                ),
                None => format!("{pct:.0}%"),
            }
        }
        None => "--%".to_string(),
    }
}

/// (label, window) for each row a block shows. Before the first poll the
/// provider's default labels are shown with empty values.
pub fn block_rows<'u>(provider: &Provider, usage: Option<&'u Usage>) -> Vec<(String, Option<&'u LimitWindow>)> {
    let defaults = provider.rows;
    let first = defaults.first().copied().unwrap_or("5h");
    let last = defaults.last().copied().unwrap_or("7d");
    match usage {
        Some(u) if u.session.is_some() || u.weekly.is_some() => {
            let mut rows = Vec::new();
            if let Some(w) = &u.session {
                rows.push((u.session_label.clone().unwrap_or_else(|| first.to_string()), Some(w)));
            }
            if let Some(w) = &u.weekly {
                rows.push((u.weekly_label.clone().unwrap_or_else(|| last.to_string()), Some(w)));
            }
            rows
        }
        _ => defaults.iter().map(|l| (l.to_string(), None)).collect(),
    }
}

struct Row {
    label: (IDWriteTextLayout, f32, f32),
    value: (IDWriteTextLayout, f32, f32),
    percent: Option<f64>,
}

/// Measured block, positions relative to the block's left edge.
struct Laid<'a> {
    block: &'a Block<'a>,
    rows: Vec<Row>,
    x_bar: f32,
    x_value: f32,
    width: f32,
}

impl Renderer {
    pub fn new() -> Result<Self> {
        // SAFETY: plain factory creation calls with valid arguments.
        let (d2d, dwrite) = unsafe {
            (
                D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?,
            )
        };
        Ok(Self { d2d, dwrite, logo_cache: RefCell::new(HashMap::new()) })
    }

    pub(crate) fn text_format(&self, size: f32) -> Result<IDWriteTextFormat> {
        // SAFETY: valid UTF-16 literals and a live factory.
        unsafe {
            self.dwrite.CreateTextFormat(
                w!("Arial"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )
        }
    }

    pub(crate) fn layout(&self, text: &str, format: &IDWriteTextFormat) -> Result<(IDWriteTextLayout, f32, f32)> {
        let wide = HSTRING::from(text);
        // SAFETY: `wide` outlives the call; metrics struct is a valid out pointer.
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide, format, 10_000.0, 10_000.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout, metrics.widthIncludingTrailingWhitespace, metrics.height))
        }
    }

    /// A provider's logo resized to `size` x `size` and tinted, premultiplied BGRA.
    pub(crate) fn logo_pixels(&self, provider: &'static Provider, size: u32, rgb: [u8; 3]) -> Vec<u32> {
        let key = (provider.id, size, rgb);
        if let Some(pixels) = self.logo_cache.borrow().get(&key) {
            return pixels.clone();
        }
        let mask = GrayImage::from_raw(LOGO_MASK_SIZE, LOGO_MASK_SIZE, provider.logo.to_vec())
            .unwrap_or_else(|| GrayImage::new(1, 1));
        let resized = image::imageops::resize(&mask, size, size, image::imageops::FilterType::Lanczos3);
        let pixels = tint_mask(resized.as_raw(), rgb);
        let mut cache = self.logo_cache.borrow_mut();
        if cache.len() > 64 {
            cache.clear();
        }
        cache.insert(key, pixels.clone());
        pixels
    }

    /// Render all blocks at `height` physical pixels and `scale` = DPI / 96.
    pub fn render(&self, state: &WidgetState, height: i32, scale: f32) -> Result<Frame> {
        let height = height.max(8);
        let h = height as f32;
        let look = state.look;
        let px = |logical: u32| logical as f32 * scale;
        let format = self.text_format(px(look.font_size))?;
        let compact = state.compact.min(MAX_COMPACT);
        let with_time = compact == 0;
        let with_text = compact < 3;
        let (_, sample_w, _) = self.layout(if with_time { VALUE_WIDTH_SAMPLE } else { "100%" }, &format)?;

        // Icon (capped at the widget height, centred vertically); none when hidden.
        let icon = if look.show_icon { px(look.icon_size).round().clamp(1.0, h) } else { 0.0 };
        let icon_top = ((h - icon) / 2.0).round();
        let tile = look.icon_style == IconStyle::Tile;
        let logo = if tile { (icon * TILE_LOGO_SHARE).round().max(1.0) } else { icon };
        let logo_top = icon_top + ((icon - logo) / 2.0).round();
        let logo_left = ((icon - logo) / 2.0).round();
        let x_label = if look.show_icon { icon + px(look.gap_after_icon) } else { 0.0 };
        let bar_w = (px(look.bar_width) * if compact >= 2 { 0.5 } else { 1.0 }).round().max(4.0);
        let bar_h = px(look.bar_height).round().max(1.0);
        let gap_in_row = if with_text { px(look.gap_in_row) } else { 0.0 };

        // Measure every block.
        let mut laid = Vec::with_capacity(state.blocks.len());
        for block in &state.blocks {
            let mut rows = Vec::new();
            for (label, window) in block_rows(block.provider, block.usage) {
                let value = if with_text { row_value(window, state.now, with_time) } else { String::new() };
                rows.push(Row {
                    label: self.layout(if with_text { &label } else { "" }, &format)?,
                    value: self.layout(&value, &format)?,
                    percent: window.map(|w| w.percent),
                });
            }
            let label_w = rows.iter().map(|r| r.label.1).fold(0.0, f32::max);
            let value_w = if with_text { rows.iter().map(|r| r.value.1).fold(sample_w, f32::max) } else { 0.0 };
            let x_bar = (x_label + label_w + gap_in_row).round();
            let x_value = x_bar + bar_w + gap_in_row;
            let width = (x_value + value_w).ceil();
            laid.push(Laid { block, rows, x_bar, x_value, width });
        }
        // Tighter spacing between providers once the layout is compacted.
        let gap = (BLOCK_GAP * if compact == 0 { 1.0 } else { 0.625 } * scale).round();
        let width = (laid.iter().map(|l| l.width).sum::<f32>() + gap * laid.len().saturating_sub(1) as f32 + 2.0 * scale)
            .ceil()
            .max(1.0) as i32;

        // Where each block sits, for hover hit-testing.
        let mut hits = Vec::with_capacity(laid.len());
        let mut x = 0.0_f32;
        for l in &laid {
            hits.push((l.block.provider.id, x.round() as i32, (x + l.width).round() as i32));
            x += l.width + gap;
        }

        let (text_rgb, track_rgb) = if state.dark {
            ((241, 241, 241, 0.6), (241, 241, 241, 0.1))
        } else {
            ((0, 0, 0, 0.65), (0, 0, 0, 0.12))
        };

        // Logos, tinted per provider.
        let logo_size = logo as u32;
        let logos: Vec<Vec<u32>> = laid
            .iter()
            .map(|l| {
                if !look.show_icon {
                    return Vec::new();
                }
                let rgb = if tile { contrast_on(l.block.color) } else { l.block.color };
                self.logo_pixels(l.block.provider, logo_size, rgb)
            })
            .collect();

        with_dib(width, height, |dc, bits| {
            // SAFETY: the DC has a live 32bpp DIB of exactly width x height selected.
            unsafe {
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    usage: D2D1_RENDER_TARGET_USAGE_NONE,
                    minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
                };
                let target: ID2D1DCRenderTarget = self.d2d.CreateDCRenderTarget(&props)?;
                target.BindDC(dc, &RECT { left: 0, top: 0, right: width, bottom: height })?;
                let rt: &ID2D1RenderTarget = &target;
                rt.BeginDraw();
                rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

                let mut left = 0.0_f32;
                for (l, logo_px) in laid.iter().zip(&logos) {
                    let opacity = if l.block.stale { 0.5 } else { 1.0 };
                    let [fr, fg, fb] = l.block.color;
                    let fill_rgb = (fr, fg, fb, 1.0);
                    let text_brush = rt.CreateSolidColorBrush(&color(text_rgb, opacity), None)?;
                    let track_brush = rt.CreateSolidColorBrush(&color(track_rgb, opacity), None)?;
                    let fill_brush = rt.CreateSolidColorBrush(&color(fill_rgb, opacity), None)?;

                    if look.show_icon {
                        if tile {
                            let radius = px(look.icon_radius).min(icon / 2.0);
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F { left, top: icon_top, right: left + icon, bottom: icon_top + icon },
                                    radiusX: radius,
                                    radiusY: radius,
                                },
                                &rt.CreateSolidColorBrush(&color(fill_rgb, 1.0), None)?,
                            );
                        }
                        let bitmap = rt.CreateBitmap(
                            D2D_SIZE_U { width: logo_size, height: logo_size },
                            Some(logo_px.as_ptr().cast()),
                            logo_size * 4,
                            &D2D1_BITMAP_PROPERTIES {
                                pixelFormat: D2D1_PIXEL_FORMAT {
                                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                                },
                                dpiX: 96.0,
                                dpiY: 96.0,
                            },
                        )?;
                        let x = left + logo_left;
                        rt.DrawBitmap(
                            &bitmap,
                            Some(&D2D_RECT_F { left: x, top: logo_top, right: x + logo, bottom: logo_top + logo }),
                            1.0,
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            None,
                        );
                    }

                    // Rows spaced evenly over the height (CSS `space-evenly`).
                    let n = l.rows.len().max(1) as f32;
                    let row_h = l.rows.iter().map(|r| r.label.2.max(r.value.2)).fold(bar_h, f32::max);
                    let row_gap = ((h - n * row_h) / (n + 1.0)).max(0.0);
                    for (i, row) in l.rows.iter().enumerate() {
                        let cy = row_gap * (i as f32 + 1.0) + row_h * (i as f32 + 0.5);
                        let (label, _, lh) = &row.label;
                        rt.DrawTextLayout(
                            Vector2 { X: left + x_label, Y: (cy - lh / 2.0).round() },
                            label,
                            &text_brush,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );

                        let x_bar = left + l.x_bar;
                        let top = (cy - bar_h / 2.0).round();
                        let radius = bar_h / 2.0;
                        rt.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: x_bar, top, right: x_bar + bar_w, bottom: top + bar_h },
                                radiusX: radius,
                                radiusY: radius,
                            },
                            &track_brush,
                        );
                        if let Some(pct) = row.percent.filter(|p| *p > 0.0) {
                            let fill_w = (bar_w * (pct.min(100.0) as f32) / 100.0).max(1.0);
                            let r = radius.min(fill_w / 2.0);
                            rt.FillRoundedRectangle(
                                &D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F { left: x_bar, top, right: x_bar + fill_w, bottom: top + bar_h },
                                    radiusX: r,
                                    radiusY: radius,
                                },
                                &fill_brush,
                            );
                        }

                        let (value, _, vh) = &row.value;
                        rt.DrawTextLayout(
                            Vector2 { X: left + l.x_value, Y: (cy - vh / 2.0).round() },
                            value,
                            &text_brush,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );
                    }
                    left += l.width + gap;
                }
                rt.EndDraw(None, None)?;
            }
            let mut pixels = bits.to_vec();
            // Fully transparent pixels would let clicks fall through to the
            // taskbar; alpha 1 is invisible but keeps the whole rect clickable.
            for p in &mut pixels {
                if *p >> 24 == 0 {
                    *p = 0x0100_0000;
                }
            }
            Ok(Frame { width, height, pixels, hits })
        })
    }
}

/// Run `f` with a memory DC holding a top-down 32bpp DIB of the given size.
pub(crate) fn with_dib<T>(width: i32, height: i32, f: impl FnOnce(HDC, &mut [u32]) -> Result<T>) -> Result<T> {
    // SAFETY: GDI objects created here are released before returning; the
    // pixel slice is only used while the DIB is alive.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) => b,
            Err(e) => {
                let _ = DeleteDC(dc);
                return Err(e);
            }
        };
        let old = SelectObject(dc, HGDIOBJ(bitmap.0));
        let slice = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
        let result = f(dc, slice);
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        result
    }
}

/// Show `frame` on a layered window (position is managed separately).
pub fn present(hwnd: HWND, frame: &Frame) -> Result<()> {
    with_dib(frame.width, frame.height, |dc, bits| {
        bits.copy_from_slice(&frame.pixels);
        // SAFETY: `dc` holds the DIB just filled; hwnd is a layered window.
        unsafe {
            let screen = GetDC(None);
            let size = SIZE { cx: frame.width, cy: frame.height };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let result = UpdateLayeredWindow(
                hwnd,
                Some(screen),
                None,
                Some(&size),
                Some(dc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            ReleaseDC(None, screen);
            result
        }
    })
}

/// Composite `frame` over a taskbar-coloured strip and save as PNG
/// (for `--render-png`). `margin` is the gap around the widget in pixels.
pub fn save_preview_png(
    frame: &Frame,
    background: [u8; 3],
    margin_x: u32,
    margin_y: u32,
    path: &std::path::Path,
) -> std::result::Result<(), String> {
    let width = frame.width as u32 + 2 * margin_x;
    let height = frame.height as u32 + 2 * margin_y;
    let [br, bg, bb] = background.map(u32::from);
    let mut img = RgbaImage::from_pixel(width, height, image::Rgba([background[0], background[1], background[2], 255]));
    for (i, &p) in frame.pixels.iter().enumerate() {
        let x = i as u32 % frame.width as u32 + margin_x;
        let y = i as u32 / frame.width as u32 + margin_y;
        let inv = 255 - (p >> 24);
        // Source is premultiplied: out = src + dst * (1 - a).
        let mix = |src: u32, dst: u32| ((src + (dst * inv + 127) / 255).min(255)) as u8;
        img.put_pixel(
            x,
            y,
            image::Rgba([mix((p >> 16) & 0xff, br), mix((p >> 8) & 0xff, bg), mix(p & 0xff, bb), 255]),
        );
    }
    img.save(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colors() {
        assert_eq!(parse_hex_color("#D97757"), Some([0xD9, 0x77, 0x57]));
        assert_eq!(parse_hex_color("10a37f"), Some([0x10, 0xA3, 0x7F]));
        assert_eq!(parse_hex_color("#fff"), None);
        assert_eq!(parse_hex_color("#gg0000"), None);
    }

    #[test]
    fn tint_is_premultiplied() {
        let px = tint_mask(&[0, 128, 255], [200, 100, 50]);
        assert_eq!(px[0], 0);
        assert_eq!(px[1], (128 << 24) | (100 << 16) | (50 << 8) | 25);
        assert_eq!(px[2], 0xFFC8_6432);
    }

    #[test]
    fn tile_logo_contrasts_with_its_tile() {
        assert_eq!(contrast_on([0xD9, 0x77, 0x57]), [0xff, 0xff, 0xff]);
        assert_eq!(contrast_on([0xff, 0xff, 0xff]), [0x1c, 0x1d, 0x1f]);
        assert_eq!(contrast_on([0xff, 0xe4, 0x32]), [0x1c, 0x1d, 0x1f]);
    }
}

/// Show `frame` on a top-level layered window at screen position `at`.
pub fn present_at(hwnd: HWND, frame: &Frame, at: POINT) -> Result<()> {
    with_dib(frame.width, frame.height, |dc, bits| {
        bits.copy_from_slice(&frame.pixels);
        // SAFETY: `dc` holds the DIB just filled; hwnd is a layered window.
        unsafe {
            let screen = GetDC(None);
            let size = SIZE { cx: frame.width, cy: frame.height };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let result = UpdateLayeredWindow(
                hwnd,
                Some(screen),
                Some(&at),
                Some(&size),
                Some(dc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            ReleaseDC(None, screen);
            result
        }
    })
}
