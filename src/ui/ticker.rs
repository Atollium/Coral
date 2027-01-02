use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    motion::{self, Tween},
    text::Text,
    theme,
};

#[derive(Default)]
pub struct Ticker {
    value: String,
    before: String,
    roll: Tween,
}

impl Ticker {
    pub fn set(&mut self, value: &str, now: Instant) {
        if self.value == value {
            return;
        }
        self.before = std::mem::replace(&mut self.value, value.into());
        if self.before.is_empty() {
            return;
        }
        self.roll = Tween::new(0.0);
        self.roll.go(1.0, motion::ROLL, now);
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.roll.animating(now)
    }

    pub fn width(&self, text: &mut Text, style: theme::Type) -> u32 {
        text.measure(&self.value, style).0
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        text: &mut Text,
        style: theme::Type,
        scale: u32,
        color: u32,
        (x, y): (u32, u32),
        now: Instant,
    ) {
        let origin = (x * scale, y * scale);
        if !self.animating(now) {
            text.draw(canvas, &self.value, style, scale, color, origin.0, origin.1);
            return;
        }
        let before = (self.before.as_str(), origin);
        let after = (self.value.as_str(), origin);
        let progress = self.roll.value(now);
        text.draw_change(canvas, before, after, style, scale, color, progress);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_ending_at(
        &self,
        canvas: &mut PixmapMut,
        text: &mut Text,
        style: theme::Type,
        scale: u32,
        color: u32,
        (right, y): (u32, u32),
        now: Instant,
    ) {
        let end = |value: &str, text: &mut Text| {
            let width = text.measure(value, style).0;
            (right.saturating_sub(width) * scale, y * scale)
        };
        let after = end(&self.value, text);
        if !self.animating(now) {
            text.draw(canvas, &self.value, style, scale, color, after.0, after.1);
            return;
        }
        let before = (self.before.as_str(), end(&self.before, text));
        let progress = self.roll.value(now);
        let after = (self.value.as_str(), after);
        text.draw_change(canvas, before, after, style, scale, color, progress);
    }
}
