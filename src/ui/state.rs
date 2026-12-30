//! The six interaction states, shared by every interactive component.

use super::theme::Theme;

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

#[derive(Default)]
pub struct State {
    pub active: bool,
    #[allow(dead_code)] // No widget disables anything yet.
    pub disabled: bool,
    hovered: bool,
    pressed: bool,
}

impl State {
    pub fn handle(&mut self, area: Rect, input: Input) -> Response {
        let before = self.look();
        let mut clicked = false;
        match input {
            Input::At(x, y) => self.hovered = area.contains(x, y),
            Input::Gone => self.hovered = false,
            Input::Press => self.pressed = self.hovered,
            // Releasing outside cancels the click.
            Input::Release => {
                clicked = self.pressed && self.hovered && !self.disabled;
                self.pressed = false;
            }
        }
        Response {
            redraw: before != self.look(),
            clicked,
        }
    }

    /// Disabled has one look. Leaving while held shows idle.
    fn look(&self) -> (bool, bool, bool) {
        if self.disabled {
            return (false, false, false);
        }
        (self.active, self.hovered, self.pressed && self.hovered)
    }

    /// Background (None means the surface shows through) and foreground.
    pub fn colors(&self, theme: &Theme) -> (Option<u32>, u32) {
        if self.disabled {
            return (None, theme.muted);
        }
        let (active, hovered, pressed) = self.look();
        let background = match (active, hovered, pressed) {
            (false, _, true) => Some(theme.pressed),
            (false, true, _) => Some(theme.hover),
            (false, false, _) => None,
            (true, _, true) => Some(theme.accent_pressed),
            (true, true, _) => Some(theme.accent_hover),
            (true, false, _) => Some(theme.accent),
        };
        (
            background,
            if active { theme.on_accent } else { theme.text },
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
        for theme in [Theme::dark(), Theme::light()] {
            let mut seen = Vec::new();
            for active in [false, true] {
                for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
                    let state = State {
                        active,
                        hovered,
                        pressed,
                        ..Default::default()
                    };
                    let colors = state.colors(&theme);
                    assert!(!seen.contains(&colors));
                    seen.push(colors);
                }
            }
            let disabled = State {
                disabled: true,
                ..Default::default()
            };
            assert!(!seen.contains(&disabled.colors(&theme)));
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
