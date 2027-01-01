pub mod button;
mod color;
pub mod footer;
pub mod icon;
pub mod layout;
pub mod list;
pub mod motion;
pub mod popup;
pub mod scrollbar;
pub mod search_panel;
pub mod sheet;
pub mod slider;
pub mod state;
pub mod tabs;
pub mod text;
pub mod text_input;
pub mod theme;
pub mod toggle;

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

fn faded(color: u32, opacity: f32) -> u32 {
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

const SHADOW_REACH: f32 = 2.0;

pub struct Glow {
    pub offset: f32,
    pub blur: f32,
    pub spread: f32,
    pub strength: f32,
}

fn error_function(value: f32) -> f32 {
    let magnitude = value.abs();
    let base =
        1.0 + magnitude * (0.278393 + magnitude * (0.230389 + magnitude * magnitude * 0.078108));
    (1.0 - base.powi(-4)).copysign(value)
}

fn coverage(at: f32, start: f32, end: f32, deviation: f32) -> f32 {
    let scaled = |edge: f32| (at - edge) / (deviation * std::f32::consts::SQRT_2);
    (error_function(scaled(start)) - error_function(scaled(end))) / 2.0
}

pub fn glow(canvas: &mut PixmapMut, area: Rect, color: u32, shadow: Glow, scale: u32) {
    let factor = scale as f32;
    let deviation = shadow.blur * factor / 2.0;
    let left = (area.x as f32 - shadow.spread) * factor;
    let right = ((area.x + area.width) as f32 + shadow.spread) * factor;
    let top = (area.y as f32 + shadow.offset - shadow.spread) * factor;
    let bottom = ((area.y + area.height) as f32 + shadow.offset + shadow.spread) * factor;
    let reach = deviation * SHADOW_REACH;
    let (width, height) = (canvas.width(), canvas.height());
    let columns = (left - reach).max(0.0) as u32..((right + reach).max(0.0) as u32).min(width);
    let rows = (top - reach).max(0.0) as u32..((bottom + reach).max(0.0) as u32).min(height);
    let channels = color.to_le_bytes();
    let data = canvas.data_mut();
    for row in rows {
        let vertical = coverage(row as f32 + 0.5, top, bottom, deviation);
        for column in columns.clone() {
            let horizontal = coverage(column as f32 + 0.5, left, right, deviation);
            let alpha = shadow.strength * horizontal * vertical;
            let start = (row * width + column) as usize * 4;
            for (index, under) in data[start..start + 4].iter_mut().enumerate() {
                let over = if index == 3 {
                    255.0
                } else {
                    channels[index] as f32
                };
                *under = (over * alpha + *under as f32 * (1.0 - alpha)).round() as u8;
            }
        }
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
