//! A horizontal value from 0 to 1, dragged or stepped.

use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    fill_rounded, ring,
    state::{Input, Rect, State},
    theme::{self, Theme},
};

const TRACK: u32 = 4;
/// Sides of the round thumb at rest, hovered and held.
const THUMB: [u32; 3] = [10, 12, 14];
const EDGE: u32 = THUMB[2] / 2;

pub struct Slider {
    /// Active is the accent fill. Inactive, as when muted, is gray.
    pub state: State,
    pub value: f32,
    area: Rect,
    dragging: bool,
    pointer: f64,
}

impl Slider {
    pub fn new(value: f32) -> Self {
        let mut state = State::default();
        state.on_surface = true;
        Self {
            state,
            value,
            area: Rect::default(),
            dragging: false,
            pointer: 0.0,
        }
    }

    pub fn place(&mut self, area: Rect) {
        self.area = area;
    }

    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// Returns whether the look changed. A drag goes on outside the slider.
    pub fn handle(&mut self, input: Input) -> bool {
        let before = self.value;
        match input {
            Input::At(x, _) => self.pointer = x,
            Input::Press => self.dragging = self.state.hovered(),
            Input::Release => self.dragging = false,
            Input::Gone => {}
        }
        let redraw = self.state.handle(self.area, input).redraw;
        if self.dragging {
            let start = f64::from(self.area.x + EDGE);
            let length = f64::from(self.area.width.saturating_sub(2 * EDGE).max(1));
            self.value = ((self.pointer - start) / length).clamp(0.0, 1.0) as f32;
        }
        redraw || before != self.value
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.state.animating(now)
    }

    pub fn paint(&self, canvas: &mut PixmapMut, theme: &Theme, scale: u32) {
        let area = self.area;
        let length = area.width.saturating_sub(2 * EDGE);
        let filled = (length as f32 * self.value.clamp(0.0, 1.0)).round() as u32;
        let track = Rect {
            x: area.x + EDGE,
            y: area.y + (area.height - TRACK) / 2,
            width: length,
            height: TRACK,
        };
        let level = if self.dragging {
            2
        } else {
            usize::from(self.state.hovered())
        };
        let color = if self.state.active() {
            [theme.accent, theme.accent_hover, theme.accent_pressed][level]
        } else {
            [theme.muted, theme.text, theme.text][level]
        };
        fill_rounded(canvas, track, TRACK / 2, theme.pressed, scale);
        if filled > 0 {
            let done = Rect {
                width: filled.max(TRACK),
                ..track
            };
            fill_rounded(canvas, done, TRACK / 2, color, scale);
        }
        let side = THUMB[level];
        let thumb = Rect {
            x: track.x + filled - side / 2,
            y: area.y + area.height.saturating_sub(side) / 2,
            width: side,
            height: side,
        };
        fill_rounded(canvas, thumb, side / 2, color, scale);
        if self.state.focused {
            ring(canvas, area, theme::RADIUS, theme.accent_text, scale);
        }
    }
}
