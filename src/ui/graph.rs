use std::time::{Duration, Instant};

use resvg::tiny_skia::{
    FillRule, LineCap, LineJoin, Path, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Stroke,
    Transform,
};

use super::{motion, state::Rect};

pub const HEIGHT: u32 = 20;
pub const SAMPLES: usize = 60;
pub const PERIOD: Duration = Duration::from_secs(1);
const STROKE_PER_SCALE: f32 = 1.5;
const INSET: f32 = 1.0;
const FADE_DEPTH: u32 = 6;

#[derive(Clone, PartialEq)]
pub struct Trace {
    pub values: Vec<u64>,
    pub ceiling: u64,
    pub taken: Instant,
}

impl Trace {
    pub fn scrolling(&self) -> bool {
        self.taken.elapsed() < PERIOD
    }

    fn progress(&self) -> f32 {
        if motion::reduced() {
            return 1.0;
        }
        (self.taken.elapsed().as_secs_f32() / PERIOD.as_secs_f32()).min(1.0)
    }

    fn points(&self, width: f32, height: f32, ceiling: f32, scale: f32) -> Vec<(f32, f32)> {
        let step = width / (SAMPLES - 1) as f32;
        let newest = width + step * (1.0 - self.progress());
        let reach = height - 2.0 * INSET;
        let newest_first = self.values.iter().rev().take(SAMPLES + 1);
        let mut points: Vec<_> = newest_first
            .enumerate()
            .map(|(age, &value)| {
                let level = (value as f32 / ceiling.max(1.0)).min(1.0);
                let x = newest - step * age as f32;
                (x * scale, (height - INSET - reach * level) * scale)
            })
            .collect();
        points.reverse();
        points
    }
}

fn rise(from: (f32, f32), to: (f32, f32)) -> f32 {
    (to.1 - from.1) / (to.0 - from.0)
}

fn shared_rise(before: f32, after: f32) -> f32 {
    if before * after <= 0.0 {
        return 0.0;
    }
    2.0 * before * after / (before + after)
}

fn rises_at(points: &[(f32, f32)]) -> Vec<f32> {
    let secants: Vec<f32> = points
        .windows(2)
        .map(|pair| rise(pair[0], pair[1]))
        .collect();
    let (Some(&first), Some(&last)) = (secants.first(), secants.last()) else {
        return vec![0.0; points.len()];
    };
    let inner = secants.windows(2).map(|pair| shared_rise(pair[0], pair[1]));
    std::iter::once(first)
        .chain(inner)
        .chain(std::iter::once(last))
        .collect()
}

fn curve(points: &[(f32, f32)]) -> PathBuilder {
    let mut path = PathBuilder::new();
    let Some(&(first_x, first_y)) = points.first() else {
        return path;
    };
    path.move_to(first_x, first_y);
    let rises = rises_at(points);
    for (pair, rise) in points.windows(2).zip(rises.windows(2)) {
        let [(from_x, from_y), (to_x, to_y)] = [pair[0], pair[1]];
        let reach = (to_x - from_x) / 3.0;
        path.cubic_to(
            from_x + reach,
            from_y + rise[0] * reach,
            to_x - reach,
            to_y - rise[1] * reach,
            to_x,
            to_y,
        );
    }
    path
}

fn under(points: &[(f32, f32)], floor: f32) -> Option<Path> {
    let (first, last) = (points.first()?, points.last()?);
    let mut path = curve(points);
    path.line_to(last.0, floor);
    path.line_to(first.0, floor);
    path.close();
    path.finish()
}

fn fade_bottom(layer: &mut Pixmap, depth: u32) {
    let row = layer.width() as usize * 4;
    let rows = layer.data_mut().chunks_mut(row).rev().take(depth as usize);
    for (above_floor, pixels) in rows.enumerate() {
        let strength = above_floor as f32 / depth as f32;
        for byte in pixels {
            *byte = (f32::from(*byte) * strength) as u8;
        }
    }
}

pub fn paint(
    canvas: &mut PixmapMut,
    trace: &Trace,
    ceiling: f32,
    area: Rect,
    line: u32,
    shade: u32,
    scale: u32,
) {
    let Some(mut layer) = Pixmap::new(area.width * scale, area.height * scale) else {
        return;
    };
    let points = trace.points(area.width as f32, area.height as f32, ceiling, scale as f32);
    let same = Transform::identity();
    if let Some(path) = under(&points, (area.height * scale) as f32) {
        let paint = super::paint(shade);
        layer.fill_path(&path, &paint, FillRule::Winding, same, None);
        fade_bottom(&mut layer, FADE_DEPTH * scale);
    }
    if let Some(path) = curve(&points).finish() {
        let stroke = Stroke {
            width: STROKE_PER_SCALE * scale as f32,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        layer.stroke_path(&path, &super::paint(line), &stroke, same, None);
    }
    let (x, y) = ((area.x * scale) as i32, (area.y * scale) as i32);
    canvas.draw_pixmap(x, y, layer.as_ref(), &PixmapPaint::default(), same, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_slopes_through_samples_and_flattens_at_turns() {
        let climbing = [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)];
        assert_eq!(rises_at(&climbing), [1.0, 1.0, 1.0]);
        let peak = [(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)];
        assert_eq!(rises_at(&peak), [1.0, 0.0, -1.0]);
    }
}
