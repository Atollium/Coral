//! A square icon button with all six interaction states.

use resvg::tiny_skia::{FillRule, Paint, PathBuilder, PixmapMut, PixmapPaint, Transform};

use super::{icon::Icon, theme::Theme};

pub const SIZE: u32 = 36;
const RADIUS: f32 = 10.0;
const ICON: u32 = 20;

#[derive(Default)]
pub struct IconButton {
    pub x: u32,
    pub y: u32,
    pub active: bool,
    hovered: bool,
    pressed: bool,
}

impl IconButton {
    pub fn new(x: u32, y: u32) -> Self {
        Self {
            x,
            y,
            ..Default::default()
        }
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        let inside = |v: f64, from: u32| v >= from as f64 && v < (from + SIZE) as f64;
        inside(x, self.x) && inside(y, self.y)
    }

    /// The pointer is at (x, y), or gone. Returns true if the look changed.
    pub fn pointer_at(&mut self, at: Option<(f64, f64)>) -> bool {
        let before = self.look();
        self.hovered = at.is_some_and(|(x, y)| self.contains(x, y));
        before != self.look()
    }

    /// Left button down. Returns true if the look changed.
    pub fn press(&mut self) -> bool {
        self.pressed = self.hovered;
        self.pressed
    }

    /// Left button up. Releasing outside the button cancels the click.
    pub fn release(&mut self) -> bool {
        let before = self.look();
        if self.pressed && self.hovered {
            self.active = !self.active;
        }
        self.pressed = false;
        before != self.look()
    }

    /// Leaving while held shows idle, so a cancelled click is visible.
    fn look(&self) -> (bool, bool, bool) {
        (self.active, self.hovered, self.pressed && self.hovered)
    }

    /// Background (None means the bar shows through) and icon color.
    fn colors(&self, theme: &Theme) -> (Option<u32>, u32) {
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

    pub fn paint(&self, canvas: &mut PixmapMut, theme: &Theme, icon: &mut Icon, scale: u32) {
        let (background, foreground) = self.colors(theme);
        let (x, y) = ((self.x * scale) as f32, (self.y * scale) as f32);
        let (size, r) = ((SIZE * scale) as f32, RADIUS * scale as f32);

        if let Some(color) = background {
            let (right, bottom) = (x + size, y + size);
            let mut path = PathBuilder::new();
            path.move_to(x + r, y);
            path.line_to(right - r, y);
            path.quad_to(right, y, right, y + r);
            path.line_to(right, bottom - r);
            path.quad_to(right, bottom, right - r, bottom);
            path.line_to(x + r, bottom);
            path.quad_to(x, bottom, x, bottom - r);
            path.line_to(x, y + r);
            path.quad_to(x, y, x + r, y);
            if let Some(path) = path.finish() {
                let mut paint = Paint::default();
                paint.set_color(super::skia(color));
                canvas.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }

        let inset = ((SIZE - ICON) / 2 * scale) as i32;
        canvas.draw_pixmap(
            x as i32 + inset,
            y as i32 + inset,
            icon.get(self.active, ICON * scale, foreground),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_states_look_different_in_both_themes() {
        for theme in [Theme::dark(), Theme::light()] {
            let mut seen = Vec::new();
            for active in [false, true] {
                for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
                    let button = IconButton {
                        active,
                        hovered,
                        pressed,
                        ..Default::default()
                    };
                    let colors = button.colors(&theme);
                    assert!(!seen.contains(&colors));
                    seen.push(colors);
                }
            }
        }
    }

    #[test]
    fn releasing_outside_cancels() {
        let mut button = IconButton::default();
        button.pointer_at(Some((5.0, 5.0)));
        button.press();
        button.pointer_at(Some((100.0, 5.0)));
        button.release();
        assert!(!button.active);
    }
}
