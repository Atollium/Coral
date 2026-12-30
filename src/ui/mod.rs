//! The design system. Widgets get every color and size from here.

pub mod button;
mod color;
pub mod icon;
pub mod layout;
pub mod list;
pub mod motion;
pub mod popup;
pub mod search_panel;
pub mod state;
pub mod text;
pub mod text_input;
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
    outline(
        px(area.x),
        px(area.y),
        px(area.width),
        px(area.height),
        px(radius),
    )
}

fn outline(x: f32, y: f32, width: f32, height: f32, r: f32) -> Option<Path> {
    let (right, bottom) = (x + width, y + height);
    let c = r * (1.0 - 0.552_285);

    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(right - r, y);
    path.cubic_to(right - c, y, right, y + c, right, y + r);
    path.line_to(right, bottom - r);
    path.cubic_to(right, bottom - c, right - c, bottom, right - r, bottom);
    path.line_to(x + r, bottom);
    path.cubic_to(x + c, bottom, x, bottom - c, x, bottom - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + c, x + c, y, x + r, y);
    path.finish()
}

fn border(canvas: &mut PixmapMut, area: Rect, radius: u32, color: u32, scale: u32) {
    let s = scale as f32;
    let half = s / 2.0;
    if let Some(path) = outline(
        area.x as f32 * s + half,
        area.y as f32 * s + half,
        area.width as f32 * s - s,
        area.height as f32 * s - s,
        radius as f32 * s - half,
    ) {
        let stroke = Stroke {
            width: s,
            ..Stroke::default()
        };
        canvas.stroke_path(&path, &paint(color), &stroke, Transform::identity(), None);
    }
}

pub fn shadow(canvas: &mut PixmapMut, x: i32, y: i32, size: (u32, u32), radius: u32, scale: u32) {
    let s = scale as f32;
    for spread in 1..=16 {
        let grow = spread as f32 * s;
        if let Some(path) = outline(
            x as f32 - grow,
            y as f32 - grow + 6.0 * s,
            size.0 as f32 + 2.0 * grow,
            size.1 as f32 + 2.0 * grow,
            radius as f32 * s + grow,
        ) {
            canvas.fill_path(
                &path,
                &paint(0x0500_0000),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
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
