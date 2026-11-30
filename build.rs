use std::path::PathBuf;

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::ExtendedColorType;

/// Edge length of the logo masks written to OUT_DIR (providers.rs reads the
/// same size). 128 px covers a 22 px logo up to 5x display scaling.
const LOGO_MASK_SIZE: u32 = 128;

/// One `<id>.svg` per provider in assets/logos (same ids as src/providers.rs).
const LOGOS: [&str; 7] = ["claude", "codex", "antigravity", "opencode", "cursor", "grok", "copilot"];

/// Rasterise a single-colour SVG logo into an 8-bit alpha mask (row-major,
/// `LOGO_MASK_SIZE` square, centred). The app tints it at run time, so no SVG
/// code ships in the executable.
fn rasterize_logo(svg: &std::path::Path, out: &std::path::Path) {
    use resvg::{tiny_skia, usvg};

    let data = std::fs::read(svg).unwrap_or_else(|e| panic!("read {}: {e}", svg.display()));
    let tree = usvg::Tree::from_data(&data, &usvg::Options::default())
        .unwrap_or_else(|e| panic!("parse {}: {e}", svg.display()));
    let size = tree.size();
    let side = LOGO_MASK_SIZE as f32;
    let scale = side / size.width().max(size.height());
    let dx = (side - size.width() * scale) / 2.0;
    let dy = (side - size.height() * scale) / 2.0;
    let mut pixmap = tiny_skia::Pixmap::new(LOGO_MASK_SIZE, LOGO_MASK_SIZE).expect("non-zero pixmap");
    resvg::render(
        &tree,
        tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, dx, dy),
        &mut pixmap.as_mut(),
    );
    let alpha: Vec<u8> = pixmap.pixels().iter().map(|p| p.alpha()).collect();
    std::fs::write(out, alpha).expect("write logo mask");
}

/// The app's own icon, one per taskbar theme (other designs in assets/icon/variants):
/// (svg, name in OUT_DIR, icon resource id). Resource 1 is also the exe's
/// icon in Explorer.
const APP_ICONS: [(&str, &str, &str); 2] = [
    // Light taskbar: black frame, white inside.
    ("assets/icon/app-light.svg", "app-light", "1"),
    // Dark taskbar: white frame, black inside.
    ("assets/icon/app-dark.svg", "app-dark", "2"),
];

/// Render a full-colour SVG at `size` x `size` as straight (unpremultiplied) RGBA.
fn rasterize_rgba(svg: &[u8], size: u32) -> Vec<u8> {
    use resvg::{tiny_skia, usvg};

    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).expect("app icon SVG parses");
    let scale = size as f32 / tree.size().width().max(tree.size().height());
    let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("non-zero pixmap");
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon");
    println!("cargo:rerun-if-changed=assets/logos");
    println!("cargo:rerun-if-changed=app.manifest");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    for id in LOGOS {
        rasterize_logo(
            &std::path::Path::new("assets/logos").join(format!("{id}.svg")),
            &out_dir.join(format!("{id}-logo.a8")),
        );
    }

    // App icons: every size drawn straight from the SVG (crisp, no
    // resampling), plus a raw 64 px RGBA copy for the settings window.
    let mut icons = Vec::new();
    for (svg_path, name, resource_id) in APP_ICONS {
        let svg = std::fs::read(svg_path).unwrap_or_else(|e| panic!("read {svg_path}: {e}"));
        std::fs::write(out_dir.join(format!("{name}-64.rgba")), rasterize_rgba(&svg, 64)).expect("write icon rgba");
        let ico_path = out_dir.join(format!("{name}.ico"));
        let frames: Vec<IcoFrame> = [16u32, 20, 24, 32, 40, 48, 64, 256]
            .iter()
            .map(|&size| {
                IcoFrame::as_png(&rasterize_rgba(&svg, size), size, size, ExtendedColorType::Rgba8)
                    .expect("icon frame encodes")
            })
            .collect();
        let file = std::fs::File::create(&ico_path).expect("create icon");
        IcoEncoder::new(file).encode_images(&frames).expect("write icon");
        icons.push((ico_path, resource_id));
    }

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        for (ico_path, resource_id) in &icons {
            res.set_icon_with_id(ico_path.to_str().expect("utf-8 OUT_DIR"), resource_id);
        }
        res.set_manifest_file("app.manifest");
        res.set("FileDescription", "WinUsage");
        res.set("ProductName", "WinUsage");
        res.compile().expect("compile Windows resources");
    }
}
