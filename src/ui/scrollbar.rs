use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    faded, fill_rounded,
    motion::{self, Tween},
    state::{mix, Fade, Input, Rect},
    theme::{self, Theme},
};

pub const WIDTH: u32 = theme::SPACE_XXS;
const WIDE: u32 = theme::STROKE_MARK + theme::SPACE_XXS;
const REACH: u32 = theme::SPACE_XS;
const SHORTEST: u32 = theme::CONTROL_S;

#[derive(Default)]
pub struct Reply {
    pub taken: bool,
    pub redraw: bool,
    pub to: Option<f32>,
}

#[derive(Clone, Copy, Default)]
pub struct Scrollbar {
    shown: Fade,
    progress: Tween,
    share: Tween,
    hover: Fade,
    hovered: bool,
    held: Fade,
    grab: Option<f32>,
    pointer: Option<(f64, f64)>,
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
            ..Self::default()
        }
    }

    pub fn follow(&mut self, old: Scrollbar, now: Instant) {
        let on = self.share.target() > 0.0;
        let mut next = old;
        if on && (old.shown.level(now) == 0.0 || old.grab.is_some()) {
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
        self.shown.animating(now)
            || self.progress.animating(now)
            || self.share.animating(now)
            || self.hover.animating(now)
            || self.held.animating(now)
    }

    pub fn over(&self) -> bool {
        self.hovered || self.grab.is_some()
    }

    fn thumb(track: Rect, share: f32, progress: f32) -> Rect {
        let height = ((track.height as f32 * share).round() as u32)
            .max(SHORTEST)
            .min(track.height);
        let travel = (track.height - height) as f32;
        Rect {
            y: track.y + (travel * progress).round() as u32,
            height,
            ..track
        }
    }

    fn reaches(track: Rect, x: f64, y: f64) -> bool {
        let area = Rect {
            x: track.x.saturating_sub(REACH),
            width: track.width + 2 * REACH,
            ..track
        };
        area.contains(x, y)
    }

    fn drag_to(&self, track: Rect, y: f64, grab: f32) -> f32 {
        let thumb = Self::thumb(track, self.share.target(), 0.0);
        let travel = (track.height - thumb.height).max(1) as f32;
        ((y as f32 - grab - track.y as f32) / travel).clamp(0.0, 1.0)
    }

    pub fn handle(&mut self, input: Input, track: Rect) -> Reply {
        let now = Instant::now();
        let on = self.share.target() > 0.0;
        let mut reply = Reply::default();
        match input {
            Input::At(x, y) => {
                self.pointer = Some((x, y));
                if let Some(grab) = self.grab {
                    reply.to = Some(self.drag_to(track, y, grab));
                } else {
                    let over = on && Self::reaches(track, x, y);
                    reply.redraw = over != self.over();
                    reply.taken = over;
                    self.hovered = over;
                    self.hover.set(over, now);
                }
            }
            Input::Press => {
                let pointer = self.pointer.filter(|_| on && self.over());
                let Some((_, y)) = pointer else {
                    return reply;
                };
                let thumb = Self::thumb(track, self.share.target(), self.progress.target());
                let within = y as f32 - thumb.y as f32;
                let inside = within >= 0.0 && within <= thumb.height as f32;
                let grab = if inside {
                    within
                } else {
                    thumb.height as f32 / 2.0
                };
                self.grab = Some(grab);
                self.held.set(true, now);
                reply.to = Some(self.drag_to(track, y, grab));
            }
            Input::Release => {
                reply.taken = self.grab.take().is_some();
                reply.redraw = reply.taken;
                self.held.set(false, now);
            }
            Input::Gone => {
                reply.redraw = self.over();
                self.grab = None;
                self.pointer = None;
                self.hovered = false;
                self.hover.set(false, now);
                self.held.set(false, now);
            }
        }
        if let Some(progress) = reply.to {
            self.progress = Tween::new(progress);
            reply.taken = true;
            reply.redraw = true;
        }
        reply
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
        let thumb = Self::thumb(track, self.share.value(now), self.progress.value(now));
        let hover = self.hover.level(now);
        let width = WIDTH + ((WIDE - WIDTH) as f32 * hover).round() as u32;
        let thumb = Rect {
            x: thumb.x.saturating_sub((width - WIDTH) / 2),
            width,
            ..thumb
        };
        let resting = mix(theme.outline, theme.muted, hover);
        let color = mix(resting, theme.text, self.held.level(now));
        fill_rounded(canvas, thumb, width / 2, faded(color, shown), scale);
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
