//! A horizontal value from 0 to 1, dragged or stepped, with its readout.

use std::time::Instant;

use resvg::tiny_skia::{FillRule, PixmapMut, Transform};

use super::{
    motion::{self, Tween},
    outline, paint, ring,
    state::{mix, Input, Rect, State},
    theme::{self, Theme},
    Assets,
};

const TRACK: f32 = 4.0;
const HANDLE: f32 = 4.0;
/// Handle height at rest, and what hovering and holding each add.
const HEIGHT: f32 = 12.0;
const GROW: f32 = 3.0;
/// Clear space between the handle and the track on each side.
const GAP: f32 = 3.0;
/// Room for "100%", and the space before it.
const READOUT: u32 = 36;
const BEFORE_READOUT: u32 = theme::SPACE_S + theme::SPACE_XS;
/// How far the track starts inside the slider, to make room for the handle.
pub const EDGE: u32 = 2;

pub struct Slider {
    /// Active is the accent fill. Inactive, as when muted, is gray.
    pub state: State,
    value: f32,
    /// The value on screen, which glides to `value`, except mid-drag.
    shown: Tween,
    /// The text at the right end.
    pub readout: String,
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
            shown: Tween::new(value),
            readout: String::new(),
            area: Rect::default(),
            dragging: false,
            pointer: 0.0,
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn set(&mut self, value: f32) {
        self.value = value.clamp(0.0, 1.0);
        self.shown.go(self.value, motion::QUICK, Instant::now());
    }

    /// The whole slider, readout included.
    pub fn place(&mut self, area: Rect) {
        self.area = area;
    }

    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// The part that takes the pointer, without the readout.
    fn track(&self) -> Rect {
        Rect {
            width: self.area.width.saturating_sub(READOUT + BEFORE_READOUT),
            ..self.area
        }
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
        let track = self.track();
        let redraw = self.state.handle(track, input).redraw;
        if self.dragging {
            let start = f64::from(track.x + EDGE);
            let length = f64::from(track.width.saturating_sub(2 * EDGE).max(1));
            self.value = ((self.pointer - start) / length).clamp(0.0, 1.0) as f32;
            // A click glides there. A drag stays under the pointer, after
            // finishing whatever is left of that glide.
            let now = Instant::now();
            if matches!(input, Input::Press) {
                self.shown.go(self.value, motion::SLOW, now);
            } else if self.value != self.shown.target() {
                match self.shown.remaining(now) {
                    Some(left) => self.shown.go(self.value, left, now),
                    None => self.shown = Tween::new(self.value),
                }
            }
        }
        redraw || before != self.value
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.state.animating(now) || self.shown.animating(now)
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let (hovered, pressed) = self.state.pointer_levels(now);
        let color = mix(
            mix(theme.muted, theme.text, hovered.max(pressed)),
            mix(
                mix(theme.accent, theme.accent_hover, hovered),
                theme.accent_pressed,
                pressed,
            ),
            self.state.active_level(now),
        );
        let track = self.track();
        let middle = track.y as f32 + track.height as f32 / 2.0;
        let start = (track.x + EDGE) as f32;
        let end = start + track.width.saturating_sub(2 * EDGE) as f32;
        // Not rounded to whole pixels, so that it glides.
        let at = start + (end - start) * self.shown.value(now);
        let mut pill = |from: f32, to: f32, height: f32, color: u32| {
            let s = scale as f32;
            let (width, height) = ((to - from) * s, height * s);
            if width < s {
                return;
            }
            let radius = width.min(height).min(theme::RADIUS as f32 * s) / 2.0;
            let top = middle * s - height / 2.0;
            if let Some(path) = outline(from * s, top, width, height, radius) {
                let same = Transform::identity();
                canvas.fill_path(&path, &paint(color), FillRule::Winding, same, None);
            }
        };
        let clear = HANDLE / 2.0 + GAP;
        pill(start, at - clear, TRACK, color);
        pill(at + clear, end, TRACK, theme.pressed);
        let height = HEIGHT + GROW * (hovered + pressed);
        pill(at - HANDLE / 2.0, at + HANDLE / 2.0, height, color);

        let (width, height) = assets.text.measure(&self.readout, theme::BODY_MUTED);
        let x = (self.area.x + self.area.width).saturating_sub(width) * scale;
        let y = (self.area.y + self.area.height.saturating_sub(height) / 2) * scale;
        let text = &mut assets.text;
        text.draw(
            canvas,
            &self.readout,
            theme::BODY_MUTED,
            scale,
            theme::BODY_MUTED.color(theme),
            x,
            y,
        );
        if self.state.focused {
            ring(canvas, self.area, theme::RADIUS, theme.accent_text, scale);
        }
    }
}
