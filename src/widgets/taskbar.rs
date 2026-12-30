//! A centered icon for each open app, in the style of Windows 11.

use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use crate::{
    services::{apps, windows::App},
    ui::{
        button::{Button, Mark, SPACING, TILE},
        layout::image,
        state::Input,
        theme::Theme,
        Assets,
    },
};

struct Item {
    app: String,
    button: Button,
}

#[derive(Default)]
pub struct Taskbar {
    items: Vec<Item>,
}

#[derive(Default)]
pub struct Response {
    pub redraw: bool,
    pub clicked: Option<String>,
}

/// Where the first of `count` buttons goes: centered on the whole bar, but
/// never left of `min`.
fn start(count: usize, bar_width: u32, min: u32) -> u32 {
    let total = (count as u32 * (TILE + SPACING)).saturating_sub(SPACING);
    (bar_width.saturating_sub(total) / 2).max(min)
}

impl Taskbar {
    /// Matches the buttons to the open apps. Buttons that stay keep their
    /// state. Returns whether anything visible changed.
    pub fn update(&mut self, apps: &[App], bar_width: u32, min_x: u32, y: u32) -> bool {
        let mut old = std::mem::take(&mut self.items);
        let mut changed = old.len() != apps.len();
        let mut x = start(apps.len(), bar_width, min_x);
        for app in apps {
            let mut item = match old.iter().position(|item| item.app == app.id) {
                Some(at) => old.remove(at),
                None => {
                    changed = true;
                    Item {
                        app: app.id.clone(),
                        button: Button::tile(x, y, image(apps::icon(&app.id))),
                    }
                }
            };
            let mark = if app.focused {
                Mark::Focused
            } else {
                Mark::Running
            };
            changed |= item.button.mark != mark || item.button.area().x != x;
            item.button.mark = mark;
            item.button.state.set_active(app.focused);
            item.button.set_x(x);
            x += TILE + SPACING;
            self.items.push(item);
        }
        changed
    }

    pub fn handle(&mut self, input: Input) -> Response {
        let mut response = Response::default();
        for item in &mut self.items {
            let button = item.button.handle(input);
            response.redraw |= button.redraw;
            if button.clicked {
                response.clicked = Some(item.app.clone());
            }
        }
        response
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.items.iter().any(|i| i.button.state.animating(now))
    }

    // shortcut: buttons past the edge of the screen are cut off; shrink or
    // scroll them once someone has that many apps open.
    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        for item in &self.items {
            item.button.paint(canvas, theme, assets, scale, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_are_centered_and_updates_report_visible_changes() {
        assert_eq!(start(1, 1000, 48), 480);
        assert_eq!(start(2, 1000, 48), 458);
        assert_eq!(start(30, 1000, 48), 48);

        let mut taskbar = Taskbar::default();
        let app = |id: &str, focused| App {
            id: id.into(),
            focused,
        };
        let both = [app("a", false), app("b", false)];
        assert!(taskbar.update(&both, 1000, 48, 4));
        assert!(!taskbar.update(&both, 1000, 48, 4));
        assert!(taskbar.update(&both, 800, 48, 4));
        assert!(taskbar.update(&[app("a", true), app("b", false)], 800, 48, 4));
        assert!(taskbar.update(&[app("b", false)], 800, 48, 4));
    }
}
