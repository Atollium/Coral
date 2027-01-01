use std::time::{Duration, Instant};

use super::{motion, theme::Theme};

const FADE: Duration = motion::QUICK;
const BRISK_FADE: Duration = Duration::from_millis(80);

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

#[derive(Clone, Copy)]
pub enum Input {
    At(f64, f64),
    Gone,
    Press,
    Release,
}

#[derive(Default)]
pub struct Response {
    pub redraw: bool,
    pub clicked: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Fade {
    on: bool,
    since: Option<(f32, Instant)>,
    brisk: bool,
}

impl Fade {
    pub fn at(on: bool) -> Self {
        Self {
            on,
            since: None,
            brisk: false,
        }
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
        let length = if self.brisk { BRISK_FADE } else { FADE };
        let step = now.saturating_duration_since(since).as_secs_f32() / length.as_secs_f32();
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
    pressed: Fade,
    held: bool,
    pub subtle: bool,
    pub row: bool,
    pub on_surface: bool,
    pub focused: bool,
    pub disabled: bool,
    pub readable: bool,
    pub nested: bool,
    pub tinted: bool,
    pub carded: bool,
    pub menu: bool,
}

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
            Input::Release => {
                clicked = self.held && hovered && !self.disabled;
                self.held = false;
            }
        }
        self.hovered.brisk = true;
        self.pressed.brisk = true;
        self.hovered.set(hovered, now);
        self.pressed.set(self.held && hovered, now);
        Response {
            redraw: before != self.look(),
            clicked,
        }
    }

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

    pub fn active(&self) -> bool {
        self.active.on
    }

    pub fn active_level(&self, now: Instant) -> f32 {
        self.active.level(now)
    }

    pub fn pointer_levels(&self, now: Instant) -> (f32, f32) {
        (self.hovered.level(now), self.pressed.level(now))
    }

    pub fn show_active(&mut self) {
        self.active = Fade::at(true);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active.set(active, Instant::now());
    }

    fn look(&self) -> (bool, bool, bool) {
        if self.disabled {
            return (false, false, false);
        }
        (self.active.on, self.hovered.on, self.pressed.on)
    }

    pub fn animating(&self, now: Instant) -> bool {
        !self.disabled
            && [self.active, self.hovered, self.pressed]
                .iter()
                .any(|fade| fade.animating(now))
    }

    fn chip_colors(&self, theme: &Theme, now: Instant) -> (Option<u32>, u32) {
        let active = self.active.level(now);
        let hovered = self.hovered.level(now);
        let pressed = self.pressed.level(now);
        let idle = mix(theme.surface, theme.hover, hovered);
        let chosen = mix(idle, theme.tint, active);
        let background = mix(chosen, theme.pressed, pressed * (1.0 - active));
        let resting = active == 0.0 && hovered == 0.0 && pressed == 0.0;
        (
            (!resting).then_some(background),
            mix(theme.text, theme.accent_text, active),
        )
    }

    pub fn colors(&self, theme: &Theme, now: Instant) -> (Option<u32>, u32) {
        if self.disabled {
            let color = if self.readable {
                theme.text
            } else {
                theme.muted
            };
            return (None, color);
        }
        if self.tinted {
            return self.chip_colors(theme, now);
        }
        let active = self.active.level(now);
        let hovered = self.hovered.level(now);
        let base = if self.menu {
            theme.menu
        } else if self.carded {
            theme.group
        } else if self.on_surface {
            theme.surface
        } else {
            theme.bg
        };
        let highlight = if self.menu {
            theme.menu_hover
        } else if self.nested {
            theme.divider
        } else {
            theme.hover
        };
        let idle = mix(base, highlight, hovered);
        let (on, on_hover, on_pressed, on_text) = if self.row && self.carded {
            (theme.tint, theme.tint, theme.row_pressed, theme.text)
        } else if self.row {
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
                theme.accent_text,
                theme.accent_line_hover,
                theme.accent_line_pressed,
                theme.on_accent_line,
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
    use super::super::theme::Accent;
    use super::*;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 36,
        height: 36,
    };

    #[test]
    fn six_states_and_disabled_look_different_in_both_themes() {
        for (theme, subtle) in [
            Theme::dark(Accent::default()),
            Theme::light(Accent::default()),
        ]
        .into_iter()
        .flat_map(|theme| [(theme, false), (theme, true)])
        {
            let mut seen = Vec::new();
            for active in [false, true] {
                for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
                    let at = |on| Fade::at(on);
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
        let theme = Theme::dark(Accent::default());
        let mut state = State::default();
        state.handle(AREA, Input::At(5.0, 5.0));
        let (_, start) = state.hovered.since.unwrap();
        assert!(state.animating(start + BRISK_FADE / 2));
        assert!(!state.animating(start + BRISK_FADE));
        assert_eq!(
            state.colors(&theme, start + BRISK_FADE).0,
            Some(theme.hover)
        );

        state.handle(AREA, Input::Press);
        let (_, start) = state.pressed.since.unwrap();
        let half = state.colors(&theme, start + BRISK_FADE / 2).0;
        assert_ne!(half, Some(theme.pressed));
        assert_eq!(
            state.colors(&theme, start + BRISK_FADE).0,
            Some(theme.pressed)
        );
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
