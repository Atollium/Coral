use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    faded, fill_rounded,
    motion::{self, Tween},
    state::{Fade, Rect},
    theme::{self, Theme},
};

pub const WIDTH: u32 = theme::SPACE_XXS;
const SHORTEST: u32 = theme::CONTROL_S;

#[derive(Clone, Copy, Default)]
pub struct Scrollbar {
    shown: Fade,
    progress: Tween,
    share: Tween,
}

impl Scrollbar {
    pub fn new(first: usize, visible: usize, len: usize) -> Self {
        if len <= visible {
            return Self::default();
        }
        Self {
            shown: Fade::at(true),
            progress: Tween::new(first as f32 / (len - visible) as f32),
            share: Tween::new(visible as f32 / len as f32),
        }
    }

    pub fn follow(&mut self, old: Scrollbar, now: Instant) {
        let on = self.share.target() > 0.0;
        let mut next = old;
        if on && old.shown.level(now) == 0.0 {
            next.progress = self.progress;
            next.share = self.share;
        } else if on {
            next.progress.go(self.progress.target(), motion::QUICK, now);
            next.share.go(self.share.target(), motion::QUICK, now);
        }
        next.shown.set(on, now);
        *self = next;
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.shown.animating(now) || self.progress.animating(now) || self.share.animating(now)
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        track: Rect,
        scale: u32,
        now: Instant,
    ) {
        let shown = self.shown.level(now);
        if shown == 0.0 {
            return;
        }
        let height = ((track.height as f32 * self.share.value(now)).round() as u32)
            .max(SHORTEST)
            .min(track.height);
        let travel = (track.height - height) as f32;
        let thumb = Rect {
            y: track.y + (travel * self.progress.value(now)).round() as u32,
            height,
            ..track
        };
        let color = faded(theme.divider, shown);
        fill_rounded(canvas, thumb, theme::RADIUS_MARK, color, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_when_everything_fits() {
        assert_eq!(Scrollbar::new(0, 5, 5).share.target(), 0.0);
        assert_eq!(Scrollbar::new(5, 5, 10).progress.target(), 1.0);
    }
}
