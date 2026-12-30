//! The design system. Widgets get every color and size from here.

pub mod button;
mod color;
pub mod icon;
pub mod layout;
pub mod motion;
pub mod popup;
pub mod state;
pub mod text;
pub mod theme;

use resvg::tiny_skia::{FillRule, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform};

use state::Rect;

/// What components draw with, cached between redraws.
#[derive(Default)]
pub struct Assets {
    pub icons: icon::Icons,
    pub text: text::Text,
}

/// A 0xAARRGGBB color for tiny-skia. Red and blue are swapped because
/// tiny-skia writes RGBA and the Wayland buffer is BGRA.
fn skia(color: u32) -> resvg::tiny_skia::Color {
    let [b, g, r, a] = color.to_le_bytes();
    resvg::tiny_skia::Color::from_rgba8(b, g, r, a)
}

/// `color` with its alpha multiplied by `opacity`.
fn faded(color: u32, opacity: f32) -> u32 {
    let [b, g, r, a] = color.to_le_bytes();
    u32::from_le_bytes([b, g, r, (a as f32 * opacity.clamp(0.0, 1.0)) as u8])
}

/// A rounded rectangle given in logical pixels, as a path in physical ones.
fn rounded(area: Rect, radius: u32, scale: u32) -> Option<Path> {
    let px = |v: u32| (v * scale) as f32;
    let (x, y, r) = (px(area.x), px(area.y), px(radius));
    let (right, bottom) = (px(area.x + area.width), px(area.y + area.height));

    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(right - r, y);
    path.quad_to(right, y, right, y + r);
    path.line_to(right, bottom - r);
    path.quad_to(right, bottom, right - r, bottom);
    path.line_to(x + r, bottom);
    path.quad_to(x, bottom, x, bottom - r);
    path.line_to(x, y + r);
    path.quad_to(x, y, x + r, y);
    path.finish()
}

fn paint(color: u32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(skia(color));
    paint
}

fn fill_rounded(canvas: &mut PixmapMut, area: Rect, radius: u32, color: u32, scale: u32) {
    if let Some(path) = rounded(area, radius, scale) {
        canvas.fill_path(
            &path,
            &paint(color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// A 2 px line just inside the edge of `area`.
fn ring(canvas: &mut PixmapMut, area: Rect, radius: u32, color: u32, scale: u32) {
    let inner = Rect {
        x: area.x + 1,
        y: area.y + 1,
        width: area.width - 2,
        height: area.height - 2,
    };
    if let Some(path) = rounded(inner, radius - 1, scale) {
        let stroke = Stroke {
            width: (2 * scale) as f32,
            ..Stroke::default()
        };
        canvas.stroke_path(&path, &paint(color), &stroke, Transform::identity(), None);
    }
}
