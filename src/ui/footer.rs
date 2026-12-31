//! The foot of a panel: a name at the left and icon buttons at the right.

use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    button::Button,
    icon::Icon,
    layout::{label, Element, Style},
    state::{Input, Rect},
    theme::{self, Theme},
    Assets,
};

const SIDE: u32 = theme::CONTROL;
pub const HEIGHT: u32 = SIDE;

pub struct Footer {
    name: Element,
    /// Where the name starts.
    at: (u32, u32),
    buttons: Vec<Button>,
}

impl Footer {
    /// `x`, `y` and `width` are those of the row. The last icon is rightmost.
    pub fn new(x: u32, y: u32, width: u32, (mark, name): (Icon, &str), icons: &[Icon]) -> Self {
        let count = icons.len() as u32;
        let buttons = icons
            .iter()
            .zip(0..count)
            .map(|(&name, i)| {
                let after = (count - i) * SIDE + (count - i - 1) * theme::SPACE_XS;
                let area = Rect {
                    x: x + width - after,
                    y,
                    width: SIDE,
                    height: SIDE,
                };
                let mut button = Button::sized(area, Element::SmallIcon(name));
                button.state.on_surface = true;
                button.state.row = true;
                button
            })
            .collect();
        Self {
            name: Element::Row(vec![Element::SmallIcon(mark), label(name)]),
            at: (x + theme::SPACE_S, y),
            buttons,
        }
    }

    pub fn area(&self, index: usize) -> Rect {
        self.buttons[index].area()
    }

    /// Draws the keyboard ring on one button, or none.
    pub fn focus(&mut self, index: Option<usize>) {
        for (i, button) in self.buttons.iter_mut().enumerate() {
            button.state.focused = index == Some(i);
        }
    }

    /// Marks the button whose menu is open, or none.
    pub fn open(&mut self, index: Option<usize>) {
        for (i, button) in self.buttons.iter_mut().enumerate() {
            button.state.set_active(index == Some(i));
        }
    }

    /// Whether to redraw, and the button that was clicked.
    pub fn handle(&mut self, input: Input) -> (bool, Option<usize>) {
        let mut redraw = false;
        let mut chosen = None;
        for (i, button) in self.buttons.iter_mut().enumerate() {
            let response = button.handle(input);
            redraw |= response.redraw;
            if response.clicked {
                chosen = Some(i);
            }
        }
        (redraw, chosen)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.buttons.iter().any(|button| button.animating(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let style = Style {
            color: theme.text,
            muted: theme.muted,
            line: theme.divider,
            fill: 0.0,
            scale,
            zoom: 1.0,
            opacity: 1.0,
        };
        let (x, y) = self.at;
        let height = self.name.size(&mut assets.text).1;
        let y = y + HEIGHT.saturating_sub(height) / 2;
        self.name.paint(canvas, assets, &style, x, y);
        for button in &self.buttons {
            button.paint(canvas, theme, assets, scale, now);
        }
    }
}
