//! The six interaction states, shared by every interactive component.

use std::time::{Duration, Instant};

use super::{faded, motion, theme::Theme};

/// How long hover takes to fade in or out.
const FADE: Duration = motion::QUICK;

/// A position and size in logical pixels.
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let inside = |v: f64, from: u32, len: u32| v >= from as f64 && v < (from + len) as f64;
        inside(x, self.x, self.width) && inside(y, self.y, self.height)
    }
}

/// What the left button or the pointer did.
#[derive(Clone, Copy)]
pub enum Input {
    /// The pointer is at (x, y).
    At(f64, f64),
    Gone,
    Press,
    Release,
}

#[derive(Default)]
pub struct Response {
    /// The look changed.
    pub redraw: bool,
    pub clicked: bool,
}

/// An on/off value that takes `FADE` to get from one end to the other.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Fade {
    on: bool,
    /// Level (0 to 1) and time at the last change.
    since: Option<(f32, Instant)>,
}

impl Fade {
    pub fn at(on: bool) -> Self {
        Self { on, since: None }
    }

    pub fn set(&mut self, on: bool, now: Instant) {
        if on != self.on {
            self.since = Some((self.level(now), now));
            self.on = on;
        }
    }

    pub fn level(&self, now: Instant) -> f32 {
        let target = if self.on { 1.0 } else { 0.0 };
        let Some((from, since)) = self.since.filter(|_| !motion::reduced()) else {
            return target;
        };
        let step = now.saturating_duration_since(since).as_secs_f32() / FADE.as_secs_f32();
        if self.on {
            (from + step).min(target)
        } else {
            (from - step).max(target)
        }
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.level(now) != if self.on { 1.0 } else { 0.0 }
    }
}

#[derive(Default)]
pub struct State {
    active: Fade,
    hovered: Fade,
    /// Held down with the pointer still on it.
    pressed: Fade,
    held: bool,
    /// Active is a quiet highlight and not an accent fill.
    pub subtle: bool,
    pub row: bool,
    /// Sits on a panel and not on the bar, so fades start from its color.
    pub on_surface: bool,
    /// Sits on a row that is highlighted too, so hover goes a step further.
    pub raised: bool,
    /// Has the keyboard. Drawn as a ring on top of any state.
    pub focused: bool,
    pub disabled: bool,
}

/// Blends two 0xAARRGGBB colors, `t` from 0 to 1.
pub fn mix(from: u32, to: u32, t: f32) -> u32 {
    let (from, to) = (from.to_be_bytes(), to.to_be_bytes());
    u32::from_be_bytes(std::array::from_fn(|i| {
        (from[i] as f32 + (to[i] as f32 - from[i] as f32) * t).round() as u8
    }))
}

impl State {
    pub fn handle(&mut self, area: Rect, input: Input) -> Response {
        let now = Instant::now();
        let before = self.look();
        let mut hovered = self.hovered.on;
        let mut clicked = false;
        match input {
            Input::At(x, y) => hovered = area.contains(x, y),
            Input::Gone => hovered = false,
            Input::Press => self.held = hovered,
            // Releasing outside cancels the click.
            Input::Release => {
                clicked = self.held && hovered && !self.disabled;
                self.held = false;
            }
        }
        self.hovered.set(hovered, now);
        self.pressed.set(self.held && hovered, now);
        Response {
            redraw: before != self.look(),
            clicked,
        }
    }

    /// Carries fades over to a rebuilt component, so they do not restart.
    pub fn carry(&mut self, old: &State) {
        let mut active = old.active;
        active.set(self.active.on, Instant::now());
        self.active = active;
        self.hovered = old.hovered;
        self.pressed = old.pressed;
        self.held = old.held;
    }

    pub fn hovered(&self) -> bool {
        self.hovered.on
    }

    /// Held down with the pointer on it.
    pub fn pressed(&self) -> bool {
        self.pressed.on
    }

    pub fn active(&self) -> bool {
        self.active.on
    }

    /// How far the look has moved to active, 0 to 1.
    pub fn active_level(&self, now: Instant) -> f32 {
        self.active.level(now)
    }

    /// How far the look has moved to hovered and to pressed, 0 to 1.
    pub fn pointer_levels(&self, now: Instant) -> (f32, f32) {
        (self.hovered.level(now), self.pressed.level(now))
    }

    pub fn set_active(&mut self, active: bool) {
        self.active.set(active, Instant::now());
    }

    /// Disabled has one look.
    fn look(&self) -> (bool, bool, bool) {
        if self.disabled {
            return (false, false, false);
        }
        (self.active.on, self.hovered.on, self.pressed.on)
    }

    /// Whether another frame is needed to finish a fade.
    pub fn animating(&self, now: Instant) -> bool {
        !self.disabled
            && [self.active, self.hovered, self.pressed]
                .iter()
                .any(|fade| fade.animating(now))
    }

    /// Background (None means the surface shows through) and foreground.
    pub fn colors(&self, theme: &Theme, now: Instant) -> (Option<u32>, u32) {
        if self.disabled {
            return (None, theme.muted);
        }
        let active = self.active.level(now);
        let hovered = self.hovered.level(now);
        // Fades run between solid colors, starting from what is behind.
        // Its fill fades in over the row, whatever color the row has by then.
        if self.raised {
            let (hovered, pressed) = self.pointer_levels(now);
            let shown = hovered.max(pressed);
            let fill = mix(theme.row_pressed, theme.pressed, pressed);
            return ((shown > 0.0).then(|| faded(fill, shown)), theme.text);
        }
        let base = if self.on_surface {
            theme.surface
        } else {
            theme.bg
        };
        let idle = mix(base, theme.hover, hovered);
        let (on, on_hover, on_pressed, on_text) = if self.row {
            (theme.row, theme.row_hover, theme.row_pressed, theme.text)
        } else if self.subtle {
            (
                theme.selected,
                theme.selected_hover,
                theme.selected_pressed,
                theme.text,
            )
        } else {
            (
                theme.accent,
                theme.accent_hover,
                theme.accent_pressed,
                theme.on_accent,
            )
        };
        let background = mix(
            mix(idle, mix(on, on_hover, hovered), active),
            mix(theme.pressed, on_pressed, active),
            self.pressed.level(now),
        );
        let resting = active == 0.0 && hovered == 0.0 && self.pressed.level(now) == 0.0;
        (
            (!resting).then_some(background),
            mix(theme.text, on_text, active),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 36,
        height: 36,
    };

    #[test]
    fn six_states_and_disabled_look_different_in_both_themes() {
        for (theme, subtle) in [Theme::dark(), Theme::light()]
            .into_iter()
            .flat_map(|theme| [(theme, false), (theme, true)])
        {
            let mut seen = Vec::new();
            for active in [false, true] {
                for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
                    let at = |on| Fade { on, since: None };
                    let state = State {
                        active: at(active),
                        hovered: at(hovered),
                        pressed: at(pressed),
                        subtle,
                        ..Default::default()
                    };
                    let colors = state.colors(&theme, Instant::now());
                    assert!(!seen.contains(&colors));
                    seen.push(colors);
                }
            }
            let disabled = State {
                disabled: true,
                ..Default::default()
            };
            assert!(!seen.contains(&disabled.colors(&theme, Instant::now())));
        }
    }

    #[test]
    fn click_needs_release_inside() {
        let mut state = State::default();
        state.handle(AREA, Input::At(5.0, 5.0));
        state.handle(AREA, Input::Press);
        assert!(state.handle(AREA, Input::Release).clicked);

        state.handle(AREA, Input::Press);
        state.handle(AREA, Input::At(100.0, 5.0));
        assert!(!state.handle(AREA, Input::Release).clicked);
    }

    #[test]
    fn hover_and_press_fade() {
        let theme = Theme::dark();
        let mut state = State::default();
        state.handle(AREA, Input::At(5.0, 5.0));
        let (_, start) = state.hovered.since.unwrap();
        assert!(state.animating(start + FADE / 2));
        assert!(!state.animating(start + FADE));
        assert_eq!(state.colors(&theme, start + FADE).0, Some(theme.hover));

        state.handle(AREA, Input::Press);
        let (_, start) = state.pressed.since.unwrap();
        let half = state.colors(&theme, start + FADE / 2).0;
        assert_ne!(half, Some(theme.pressed));
        assert_eq!(state.colors(&theme, start + FADE).0, Some(theme.pressed));
    }

    #[test]
    fn disabled_ignores_the_pointer() {
        let mut state = State {
            disabled: true,
            ..Default::default()
        };
        assert!(!state.handle(AREA, Input::At(5.0, 5.0)).redraw);
        assert!(!state.handle(AREA, Input::Press).redraw);
        assert!(!state.handle(AREA, Input::Release).clicked);
    }
}
