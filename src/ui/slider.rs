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
const HEIGHT: f32 = 12.0;
const GROW: f32 = 3.0;
const GAP: f32 = 3.0;
const READOUT: u32 = 36;
const BEFORE_READOUT: u32 = theme::SPACE_S + theme::SPACE_XS;
pub const EDGE: u32 = 2;

pub struct Slider {
    pub state: State,
    value: f32,
    shown: Tween,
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

    pub fn place(&mut self, area: Rect) {
        self.area = area;
    }

    pub fn dragging(&self) -> bool {
        self.dragging
    }

    fn track(&self) -> Rect {
        Rect {
            width: self.area.width.saturating_sub(READOUT + BEFORE_READOUT),
            ..self.area
        }
    }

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
            self.drag(track, input);
        }
        redraw || before != self.value
    }

    fn drag(&mut self, track: Rect, input: Input) {
        let start = f64::from(track.x + EDGE);
        let length = f64::from(track.width.saturating_sub(2 * EDGE).max(1));
        self.value = ((self.pointer - start) / length).clamp(0.0, 1.0) as f32;
        let now = Instant::now();
        if matches!(input, Input::Press) {
            self.shown.go(self.value, motion::SLOW, now);
            return;
        }
        if self.value == self.shown.target() {
            return;
        }
        match self.shown.remaining(now) {
            Some(left) => self.shown.go(self.value, left, now),
            None => self.shown = Tween::new(self.value),
        }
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
                mix(theme.accent_text, theme.accent_line_hover, hovered),
                theme.accent_line_pressed,
                pressed,
            ),
            self.state.active_level(now),
        );
        let track = self.track();
        let middle = track.y as f32 + track.height as f32 / 2.0;
        let start = (track.x + EDGE) as f32;
        let end = start + track.width.saturating_sub(2 * EDGE) as f32;
        let at = start + (end - start) * self.shown.value(now);
        let mut pill = |from: f32, to: f32, height: f32, color: u32| {
            let pixel = scale as f32;
            let (width, height) = ((to - from) * pixel, height * pixel);
            if width < pixel {
                return;
            }
            let radius = width.min(height).min(theme::RADIUS as f32 * pixel) / 2.0;
            let top = middle * pixel - height / 2.0;
            if let Some(path) = outline(from * pixel, top, width, height, radius) {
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
