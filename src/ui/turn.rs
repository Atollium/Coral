use std::time::Instant;

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use super::{
    fill_rounded,
    motion::{self, Tween},
    state::Rect,
    theme,
};

const SHIFT: f32 = (2 * theme::SPACE_S) as f32;

#[derive(Clone, Copy)]
pub enum Axis {
    Across,
    Down,
}

#[derive(Clone, Copy)]
pub struct Turn {
    axis: Axis,
    direction: f32,
    at: Tween,
}

impl Turn {
    pub fn new(from: usize, to: usize, axis: Axis, now: Instant) -> Self {
        let mut at = Tween::new(0.0);
        at.go(1.0, motion::SLOW, now);
        let backward = matches!(axis, Axis::Across) && to < from;
        Self {
            axis,
            direction: if backward { -1.0 } else { 1.0 },
            at,
        }
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.at.animating(now)
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        area: Rect,
        surface: u32,
        scale: u32,
        now: Instant,
        draw: impl FnOnce(&mut PixmapMut),
    ) {
        let (Some(mut layer), Some(mut view)) = (
            Pixmap::new(canvas.width(), canvas.height()),
            Pixmap::new(area.width * scale, area.height * scale),
        ) else {
            return;
        };
        fill_rounded(&mut layer.as_mut(), area, 0, surface, scale);
        draw(&mut layer.as_mut());
        let shown = self.at.value(now);
        let shift = (self.direction * SHIFT * (1.0 - shown) * scale as f32).round() as i32;
        let (right, down) = match self.axis {
            Axis::Across => (shift, 0),
            Axis::Down => (0, shift),
        };
        let (left, top) = ((area.x * scale) as i32, (area.y * scale) as i32);
        view.draw_pixmap(
            right - left,
            down - top,
            layer.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        let faded = PixmapPaint {
            opacity: shown,
            ..PixmapPaint::default()
        };
        canvas.draw_pixmap(
            left,
            top,
            view.as_ref(),
            &faded,
            Transform::identity(),
            None,
        );
    }
}
