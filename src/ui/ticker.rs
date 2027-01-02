use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    faded,
    motion::{self, Tween},
    text::{rises, Text},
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
    pub fn paint_starting_at(
        &self,
        canvas: &mut PixmapMut,
        text: &mut Text,
        style: theme::Type,
        scale: u32,
        color: u32,
        (left, y): (u32, u32),
        now: Instant,
    ) {
        let origin = |_: u32| (left * scale, y);
        self.paint(canvas, text, style, scale, color, origin, now);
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
        let origin = |width: u32| (right.saturating_sub(width) * scale, y);
        self.paint(canvas, text, style, scale, color, origin, now);
    }

    #[allow(clippy::too_many_arguments)]
    fn paint(
        &self,
        canvas: &mut PixmapMut,
        text: &mut Text,
        style: theme::Type,
        scale: u32,
        color: u32,
        origin: impl Fn(u32) -> (u32, u32),
        now: Instant,
    ) {
        let end = |value: &str, text: &mut Text| origin(text.measure(value, style).0);
        let after = end(&self.value, text);
        if !self.animating(now) {
            text.draw(canvas, &self.value, style, scale, color, after.0, after.1);
            return;
        }
        let before = (self.before.as_str(), end(&self.before, text));
        let progress = self.roll.value(now);
        if reworded(&self.before, &self.value) {
            // Digits would slide past each other, so fade the old time out first.
            let (value, at, opacity) = if progress < 0.5 {
                (before.0, before.1, 1.0 - 2.0 * progress)
            } else {
                (self.value.as_str(), after, 2.0 * progress - 1.0)
            };
            let color = faded(color, opacity);
            text.draw(canvas, value, style, scale, color, at.0, at.1);
            return;
        }
        let after = (self.value.as_str(), after);
        let rising = rises(&self.before, &self.value);
        text.draw_change(canvas, before, after, style, scale, color, progress, rising);
    }
}

// 24-hour and 12-hour times end differently.
fn reworded(before: &str, after: &str) -> bool {
    let number = |value: &str| value.ends_with(|last: char| last.is_ascii_digit());
    number(before) != number(after)
}
