use std::{f32::consts::TAU, sync::LazyLock, time::Instant};

use resvg::tiny_skia::{LineCap, PathBuilder, PixmapMut, Stroke, Transform};

use super::{motion, theme};

pub const SIDE: u32 = theme::ICON_XS;
const PERIOD_SECONDS: f32 = 0.8;
const SWEEP: f32 = 0.75 * TAU;
const SEGMENTS: u16 = 24;
const STROKE_PER_SCALE: f32 = 1.5;

static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);

fn angle_now() -> f32 {
    if motion::reduced() {
        return 0.0;
    }
    (EPOCH.elapsed().as_secs_f32() / PERIOD_SECONDS).fract() * TAU
}

pub fn paint(canvas: &mut PixmapMut, x: u32, y: u32, color: u32, scale: u32) {
    let scale = scale as f32;
    let half = SIDE as f32 / 2.0;
    let (center_x, center_y) = ((x as f32 + half) * scale, (y as f32 + half) * scale);
    let radius = (half - 1.0) * scale;
    let start = angle_now();
    let point = |segment: u16| {
        let angle = start + SWEEP * f32::from(segment) / f32::from(SEGMENTS);
        (
            center_x + radius * angle.cos(),
            center_y + radius * angle.sin(),
        )
    };
    let mut path = PathBuilder::new();
    let (first_x, first_y) = point(0);
    path.move_to(first_x, first_y);
    for segment in 1..=SEGMENTS {
        let (next_x, next_y) = point(segment);
        path.line_to(next_x, next_y);
    }
    let Some(path) = path.finish() else {
        return;
    };
    let stroke = Stroke {
        width: STROKE_PER_SCALE * scale,
        line_cap: LineCap::Round,
        ..Stroke::default()
    };
    let paint = super::paint(color);
    canvas.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}
