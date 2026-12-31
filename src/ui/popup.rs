//! A panel of buttons, used with the pointer or the keyboard.

use std::{ops::Range, time::Instant};

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use super::{
    border,
    button::{self, Button},
    divider, fill_rounded,
    layout::{parted, Element},
    motion::{self, Tween},
    state::{Input, Rect},
    text_input::TextInput,
    theme::{self, Theme},
    Assets,
};

pub const WIDTH: u32 = 220;
pub const PADDING: u32 = theme::PANEL_PADDING;
pub const GAP: u32 = theme::MENU_GAP;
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

/// The change from what a popup showed before.
#[derive(Clone, Copy)]
struct Turn {
    /// 0 to 1.
    at: Tween,
    /// Where the new content comes from: 1 is the right, -1 the left, and 0
    /// only changes the height.
    side: f32,
    /// The panel's height before.
    height: u32,
}

/// The rows of a scrolling list, which move together and are cut off at its
/// edges.
pub struct Listing {
    /// Which of the items they are.
    pub items: Range<usize>,
    pub top: u32,
    pub bottom: u32,
    /// The first row of the whole list that is in view.
    pub first: usize,
}

pub struct Popup {
    pub items: Vec<Button>,
    size: (u32, u32),
    focus: Option<usize>,
    /// The width of a panel that follows its text, centered in `size`.
    panel: Option<Tween>,
    pub visible: Option<Rect>,
    /// A text field among the buttons.
    pub field: Option<TextInput>,
    /// The top of a dividing line.
    pub dividers: Vec<u32>,
    pub list: Option<Listing>,
    /// Rows on their way out of the list. They take no input.
    pub leaving: Vec<Button>,
    pub pointer: Option<(f64, f64)>,
    turn: Option<Turn>,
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
            panel: None,
            visible: None,
            field: None,
            dividers: Vec::new(),
            list: None,
            leaving: Vec::new(),
            pointer: None,
            turn: None,
        }
    }

    /// Width and height in logical pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Sets the text of a one-item panel, which glides to its new width. It
    /// can be no wider than `size`.
    pub fn set_text(&mut self, text: &str, assets: &mut Assets) {
        let width = parted(text).size(&mut assets.text).0 + 2 * theme::SPACE_S;
        let width = width.min(self.size.0) as f32;
        match &mut self.panel {
            Some(panel) => panel.go(width, motion::QUICK, Instant::now()),
            None => self.panel = Some(Tween::new(width)),
        }
        if let Some(item) = self.items.first_mut() {
            item.content = parted(text);
        }
    }

    pub fn handle(&mut self, input: Input) -> Response {
        let mut response = Response::default();
        match input {
            Input::At(x, y) => self.pointer = Some((x, y)),
            Input::Gone => self.pointer = None,
            Input::Press | Input::Release => {}
        }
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
                let from = self.focus.unwrap_or(if back { 0 } else { count - 1 });
                let step = if back { count - 1 } else { 1 };
                // Disabled items are passed over.
                let next = (1..=count)
                    .map(|n| (from + n * step) % count)
                    .find(|&i| !self.items[i].state.disabled);
                if next.is_some() {
                    self.set_focus(next);
                    response.redraw = true;
                }
            }
            _ => {}
        }
        response
    }

    /// The height of the visible panel as drawn now.
    fn drawn_height(&self, now: Instant) -> Option<u32> {
        let end = self.visible?.height;
        Some(self.turn.map_or(end, |turn| {
            let (start, end) = (turn.height as f32, end as f32);
            (start + (end - start) * turn.at.value(now)).round() as u32
        }))
    }

    /// Starts from how `old` looks. `side` is that of `Turn`.
    pub fn turn_from(&mut self, old: &Popup, side: f32, now: Instant) {
        let (Some(new), Some(height)) = (self.visible, old.drawn_height(now)) else {
            return;
        };
        // An update that keeps the size leaves a running change alone.
        if side == 0.0 && old.visible.is_some_and(|old| old.height == new.height) {
            self.turn = old.turn;
            return;
        }
        self.turn = Some(Turn {
            at: Tween::appear(now),
            side,
            height,
        });
    }

    pub fn focus(&self) -> Option<usize> {
        self.focus
    }

    pub fn set_focus(&mut self, focus: Option<usize>) {
        self.focus = focus;
        for (i, item) in self.items.iter_mut().enumerate() {
            item.state.focused = focus == Some(i);
        }
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.panel.is_some_and(|panel| panel.animating(now))
            || self.turn.is_some_and(|turn| turn.at.animating(now))
            || self.items.iter().any(|item| item.animating(now))
            || self.field.as_ref().is_some_and(|f| f.animating(now))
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
        let shown = self
            .panel
            .map_or(width, |panel| panel.value(now).round() as u32);
        let mut panel = self.visible.unwrap_or(Rect {
            x: (width - shown) / 2,
            y: 0,
            width: shown,
            height,
        });
        let turn = self.turn.filter(|turn| turn.at.animating(now));
        // How far below its final place the top edge still is.
        let mut lift = 0;
        if let (Some(_), Some(drawn)) = (turn, self.drawn_height(now)) {
            // A panel over a bottom bar grows upward.
            if toward > 0.0 {
                lift = panel.height as i32 - drawn as i32;
                panel.y = panel.y.saturating_add_signed(lift);
            }
            panel.height = drawn;
        }
        fill_rounded(canvas, panel, RADIUS, theme.surface, scale);
        if self.panel.is_none() {
            match turn {
                None => self.paint_parts(canvas, theme, assets, panel, 0, scale, now),
                Some(turn) => {
                    let (w, h) = (canvas.width(), canvas.height());
                    if let Some(mut layer) = Pixmap::new(w, h) {
                        // Opaque under the content, so text blends as usual.
                        fill_rounded(&mut layer.as_mut(), panel, RADIUS, theme.surface, scale);
                        let lift = if turn.side == 0.0 { lift } else { 0 };
                        let target = &mut layer.as_mut();
                        self.paint_parts(target, theme, assets, panel, lift, scale, now);
                        // Nothing shows outside the panel.
                        let row = w as usize * 4;
                        let data = layer.data_mut();
                        let top = ((panel.y * scale) as usize * row).min(data.len());
                        let bottom = (panel.y + panel.height) * scale;
                        let bottom = (bottom as usize * row).min(data.len());
                        data[..top].fill(0);
                        data[bottom..].fill(0);
                        let at = turn.at.value(now);
                        let offset = turn.side * SLIDE * (1.0 - at) * scale as f32;
                        let paint = PixmapPaint {
                            opacity: if turn.side == 0.0 { 1.0 } else { at },
                            ..PixmapPaint::default()
                        };
                        let (x, same) = (offset.round() as i32, Transform::identity());
                        canvas.draw_pixmap(x, 0, layer.as_ref(), &paint, same, None);
                    }
                }
            }
            border(canvas, panel, RADIUS, theme.border, scale);
        } else if let Some(mut layer) = Pixmap::new(shown * scale, height * scale) {
            // Drawn apart, so that text is cut off where the panel ends.
            for item in &self.items {
                item.paint(&mut layer.as_mut(), theme, assets, scale, now);
            }
            let (x, same) = ((panel.x * scale) as i32, Transform::identity());
            canvas.draw_pixmap(x, 0, layer.as_ref(), &PixmapPaint::default(), same, None);
            border(canvas, panel, RADIUS, theme.border, scale);
        }
        if appear < 1.0 {
            fade_and_slide(
                canvas,
                appear,
                toward * SLIDE * (1.0 - appear) * scale as f32,
            );
        }
    }

    /// The line, the field and the buttons.
    #[allow(clippy::too_many_arguments)]
    fn paint_parts(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        panel: Rect,
        lift: i32,
        scale: u32,
        now: Instant,
    ) {
        for &y in &self.dividers {
            let inset = theme::DIVIDER_INSET;
            let width = panel.width - 2 * inset;
            let y = y.saturating_add_signed(lift);
            divider(canvas, inset, y, width, false, theme.divider, scale);
        }
        if let Some(field) = &self.field {
            field.paint(canvas, theme, assets, scale, now);
        }
        // Only a list in the middle of scrolling needs cutting off.
        let scrolling = self
            .list
            .as_ref()
            .filter(|_| self.leaving.iter().any(|row| row.animating(now)));
        for (i, item) in self.items.iter().enumerate() {
            if scrolling.is_none_or(|list| !list.items.contains(&i)) {
                item.paint(canvas, theme, assets, scale, now);
            }
        }
        let Some(list) = scrolling else {
            return;
        };
        let Some(mut layer) = Pixmap::new(canvas.width(), canvas.height()) else {
            return;
        };
        // Text is blended with what is under it, so the layer cannot be clear.
        layer.fill(super::skia(theme.surface));
        for row in self.items[list.items.clone()].iter().chain(&self.leaving) {
            row.paint(&mut layer.as_mut(), theme, assets, scale, now);
        }
        let row = canvas.width() as usize * 4;
        let data = layer.data_mut();
        let edge = |y: u32| (y.saturating_add_signed(lift) * scale) as usize * row;
        let (top, bottom) = (edge(list.top), edge(list.bottom).min(data.len()));
        data[..top.min(bottom)].fill(0);
        data[bottom..].fill(0);
        let (paint, same) = (PixmapPaint::default(), Transform::identity());
        canvas.draw_pixmap(0, 0, layer.as_ref(), &paint, same, None);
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
