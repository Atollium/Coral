//! A panel of buttons, used with the pointer or the keyboard.

use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    border,
    button::{self, Button},
    fill_rounded,
    layout::Element,
    state::{Input, Rect},
    theme::{self, Theme},
    Assets,
};

const WIDTH: u32 = 220;
pub const PADDING: u32 = theme::SPACE_XS;
pub const GAP: u32 = theme::SPACE_XXS;
const RADIUS: u32 = theme::RADIUS_PANEL;
/// How far a popup slides while it appears.
pub const SLIDE: f32 = 8.0;

/// What a key asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Next,
    Previous,
    Left,
    Right,
    Activate,
    Menu,
    Close,
}

#[derive(Default)]
pub struct Response {
    pub redraw: bool,
    /// The item that was clicked or activated.
    pub chosen: Option<usize>,
    /// Escape was pressed.
    pub close: bool,
}

pub struct Popup {
    pub items: Vec<Button>,
    size: (u32, u32),
    focus: Option<usize>,
}

impl Popup {
    /// A column of rows, as in a menu.
    pub fn new(contents: Vec<Element>, assets: &mut Assets) -> Self {
        let items: Vec<_> = contents
            .into_iter()
            .enumerate()
            .map(|(i, content)| {
                let y = PADDING + i as u32 * (button::HEIGHT + GAP);
                let mut item = Button::new(PADDING, y, content, &mut assets.text);
                item.set_width(WIDTH - 2 * PADDING);
                item
            })
            .collect();
        let count = items.len() as u32;
        let height = count * button::HEIGHT + count.saturating_sub(1) * GAP;
        Self::placed(items, (WIDTH, height + 2 * PADDING))
    }

    /// Buttons that are already in place. Later ones lie on top.
    pub fn placed(mut items: Vec<Button>, size: (u32, u32)) -> Self {
        for item in &mut items {
            item.state.on_surface = true;
        }
        Self {
            items,
            size,
            focus: None,
        }
    }

    /// Width and height in logical pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn handle(&mut self, input: Input) -> Response {
        let mut response = Response::default();
        // Using the pointer hides the keyboard ring.
        if matches!(input, Input::Press) {
            response.redraw |= self.focus.is_some();
            self.set_focus(None);
        }
        // Only the topmost item under the pointer takes the press.
        let top = self.items.iter().rposition(|item| item.state.hovered());
        for (i, item) in self.items.iter_mut().enumerate() {
            if matches!(input, Input::Press) && Some(i) != top {
                continue;
            }
            let result = item.handle(input);
            response.redraw |= result.redraw;
            if result.clicked {
                response.chosen = Some(i);
            }
        }
        response
    }

    pub fn key(&mut self, key: Key) -> Response {
        let mut response = Response::default();
        let count = self.items.len();
        match key {
            Key::Close => response.close = true,
            Key::Activate | Key::Menu => response.chosen = self.focus,
            _ if count > 0 => {
                let back = matches!(key, Key::Previous | Key::Left);
                let next = match (back, self.focus) {
                    (false, Some(i)) => (i + 1) % count,
                    (false, None) => 0,
                    (true, Some(i)) => (i + count - 1) % count,
                    (true, None) => count - 1,
                };
                self.set_focus(Some(next));
                response.redraw = true;
            }
            _ => {}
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
        self.items.iter().any(|item| item.animating(now))
    }

    /// Paints onto a transparent canvas. `appear` goes from 0 to 1 as the
    /// popup opens, and it slides from `toward` (1 down, -1 up).
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
        appear: f32,
        toward: f32,
    ) {
        let (width, height) = self.size;
        let panel = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        fill_rounded(canvas, panel, RADIUS, theme.surface, scale);
        border(canvas, panel, RADIUS, theme.border, scale);
        for item in &self.items {
            item.paint(canvas, theme, assets, scale, now);
        }
        if appear < 1.0 {
            fade_and_slide(
                canvas,
                appear,
                toward * SLIDE * (1.0 - appear) * scale as f32,
            );
        }
    }
}

pub fn fade_and_slide(canvas: &mut PixmapMut, alpha: f32, offset: f32) {
    let row = canvas.width() as usize * 4;
    let data = canvas.data_mut();
    // Premultiplied, so every channel fades alike.
    for byte in data.iter_mut() {
        *byte = (*byte as f32 * alpha.max(0.0)) as u8;
    }
    let shift = (offset.abs() as usize * row).min(data.len());
    let len = data.len();
    if offset > 0.0 {
        data.copy_within(..len - shift, shift);
        data[..shift].fill(0);
    } else {
        data.copy_within(shift.., 0);
        data[len - shift..].fill(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::layout::label;

    #[test]
    fn keys_move_the_focus_around_and_choose() {
        let mut popup = Popup::new(vec![label("a"), label("b")], &mut Assets::default());
        assert_eq!(popup.key(Key::Activate).chosen, None);
        popup.key(Key::Previous);
        assert_eq!(popup.focus, Some(1));
        popup.key(Key::Next);
        assert_eq!(popup.focus, Some(0));
        assert_eq!(popup.key(Key::Activate).chosen, Some(0));
        assert!(popup.key(Key::Close).close);
    }
}
