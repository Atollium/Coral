use resvg::tiny_skia::{LineCap, LineJoin, PathBuilder, PixmapMut, Stroke, Transform};

use super::{divider, state::Rect, theme};

pub const HEIGHT: u32 = 20;
pub const SAMPLES: usize = 60;
pub const FULL: u8 = 100;
const STROKE_PER_SCALE: f32 = 1.5;
const INSET: f32 = 1.0;

pub fn paint(
    canvas: &mut PixmapMut,
    levels: &[u8],
    area: Rect,
    line: u32,
    baseline: u32,
    scale: u32,
) {
    let bottom = area.y + area.height - theme::DIVIDER;
    divider(canvas, area.x, bottom, area.width, false, baseline, scale);
    let step = area.width as f32 / (SAMPLES - 1) as f32;
    let right = (area.x + area.width) as f32;
    let floor = bottom as f32 - INSET;
    let reach = floor - area.y as f32 - INSET;
    let scale = scale as f32;
    let mut path = PathBuilder::new();
    for (age, &level) in levels.iter().rev().take(SAMPLES).enumerate() {
        let x = (right - step * age as f32) * scale;
        let y = (floor - reach * f32::from(level.min(FULL)) / f32::from(FULL)) * scale;
        if age == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    let Some(path) = path.finish() else {
        return;
    };
    let stroke = Stroke {
        width: STROKE_PER_SCALE * scale,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    let paint = super::paint(line);
    canvas.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}
