pub mod boot_clock;
pub mod button;
mod color;
pub mod dialog;
pub mod footer;
pub mod graph;
pub mod icon;
pub mod layout;
pub mod list;
pub mod motion;
pub mod popup;
pub mod scrollbar;
pub mod search_panel;
pub mod sheet;
pub mod slider;
pub mod spinner;
pub mod state;
pub mod tabs;
pub mod text;
pub mod text_input;
pub mod theme;
pub mod ticker;
pub mod toggle;
pub mod turn;

use resvg::tiny_skia::{FillRule, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform};

use state::Rect;

#[derive(Default)]
pub struct Assets {
    pub icons: icon::Icons,
    pub text: text::Text,
}

fn skia(color: u32) -> resvg::tiny_skia::Color {
    let [b, g, r, a] = color.to_le_bytes();
    resvg::tiny_skia::Color::from_rgba8(b, g, r, a)
}

pub fn faded(color: u32, opacity: f32) -> u32 {
    let [b, g, r, a] = color.to_le_bytes();
    u32::from_le_bytes([b, g, r, (a as f32 * opacity.clamp(0.0, 1.0)) as u8])
}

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

pub fn border(canvas: &mut PixmapMut, area: Rect, radius: u32, color: u32, scale: u32) {
    let s = scale as f32;
    let half = s / 2.0;
    if let Some(path) = outline(
        area.x as f32 * s + half,
        area.y as f32 * s + half,
        area.width as f32 * s - s,
        area.height as f32 * s - s,
        (radius as f32 * s - half).max(0.0),
    ) {
        let stroke = Stroke {
            width: s,
            ..Stroke::default()
        };
        canvas.stroke_path(&path, &paint(color), &stroke, Transform::identity(), None);
    }
}

fn paint(color: u32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(skia(color));
    paint
}

pub fn fill_rounded(canvas: &mut PixmapMut, area: Rect, radius: u32, color: u32, scale: u32) {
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

pub fn divider(
    canvas: &mut PixmapMut,
    x: u32,
    y: u32,
    length: u32,
    down: bool,
    color: u32,
    scale: u32,
) {
    let (width, height) = if down {
        (theme::DIVIDER, length)
    } else {
        (length, theme::DIVIDER)
    };
    let area = Rect {
        x,
        y,
        width,
        height,
    };
    fill_rounded(canvas, area, 0, color, scale);
}

fn ring(canvas: &mut PixmapMut, area: Rect, radius: u32, color: u32, scale: u32) {
    let half = theme::STROKE_FOCUS / 2;
    let inner = Rect {
        x: area.x + half,
        y: area.y + half,
        width: area.width - 2 * half,
        height: area.height - 2 * half,
    };
    if let Some(path) = rounded(inner, radius - half, scale) {
        let stroke = Stroke {
            width: (theme::STROKE_FOCUS * scale) as f32,
            ..Stroke::default()
        };
        canvas.stroke_path(&path, &paint(color), &stroke, Transform::identity(), None);
    }
}
