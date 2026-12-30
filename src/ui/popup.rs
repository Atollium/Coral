//! A panel of buttons, used with the pointer or the keyboard.

use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    button::{self, Button},
    fill_rounded,
    layout::Element,
    state::{Input, Rect},
    theme::Theme,
    Assets,
};

const WIDTH: u32 = 220;
const PADDING: u32 = 8;
const GAP: u32 = 4;
const RADIUS: u32 = 10;

/// What a key asks for.
#[derive(Clone, Copy)]
pub enum Key {
    Next,
    Previous,
    Activate,
    Close,
}

#[derive(Default)]
pub struct Response {
    pub redraw: bool,
    /// An item was chosen or Escape was pressed.
    pub close: bool,
}

pub struct Popup {
    items: Vec<Button>,
    focus: Option<usize>,
}

impl Popup {
    pub fn new(contents: Vec<Element>, assets: &mut Assets) -> Self {
        let items = contents
            .into_iter()
            .enumerate()
            .map(|(i, content)| {
                let y = PADDING + i as u32 * (button::HEIGHT + GAP);
                let mut item = Button::new(PADDING, y, content, &mut assets.text);
                item.set_width(WIDTH - 2 * PADDING);
                item
            })
            .collect();
        Self { items, focus: None }
    }

    /// Width and height in logical pixels.
    pub fn size(&self) -> (u32, u32) {
        let count = self.items.len() as u32;
        let height = count * button::HEIGHT + count.saturating_sub(1) * GAP;
        (WIDTH, height + 2 * PADDING)
    }

    pub fn handle(&mut self, input: Input) -> Response {
        let mut response = Response::default();
        // Using the pointer hides the keyboard ring.
        if matches!(input, Input::Press) {
            response.redraw |= self.focus.is_some();
            self.set_focus(None);
        }
        for item in &mut self.items {
            let item = item.handle(input);
            response.redraw |= item.redraw;
            response.close |= item.clicked;
        }
        response
    }

    pub fn key(&mut self, key: Key) -> Response {
        let mut response = Response::default();
        let count = self.items.len();
        match key {
            Key::Close => response.close = true,
            Key::Activate => response.close = self.focus.is_some(),
            Key::Next | Key::Previous if count > 0 => {
                let next = match (key, self.focus) {
                    (Key::Next, Some(i)) => (i + 1) % count,
                    (Key::Next, None) => 0,
                    (_, Some(i)) => (i + count - 1) % count,
                    (_, None) => count - 1,
                };
                self.set_focus(Some(next));
                response.redraw = true;
            }
            Key::Next | Key::Previous => {}
        }
        response
    }

    fn set_focus(&mut self, focus: Option<usize>) {
        self.focus = focus;
        for (i, item) in self.items.iter_mut().enumerate() {
            item.state.focused = focus == Some(i);
        }
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.items.iter().any(|item| item.state.animating(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let (width, height) = self.size();
        let panel = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        fill_rounded(canvas, panel, RADIUS, theme.surface, scale);
        for item in &self.items {
            item.paint(canvas, theme, assets, scale, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::layout::label;

    #[test]
    fn keys_move_the_focus_around_and_choose() {
        let mut popup = Popup::new(vec![label("a"), label("b")], &mut Assets::default());
        assert!(!popup.key(Key::Activate).close);
        popup.key(Key::Previous);
        assert_eq!(popup.focus, Some(1));
        popup.key(Key::Next);
        assert_eq!(popup.focus, Some(0));
        assert!(popup.key(Key::Activate).close);
        assert!(popup.key(Key::Close).close);
    }
}
