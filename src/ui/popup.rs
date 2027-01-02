use std::{ops::Range, time::Instant};

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use super::{
    border,
    button::Button,
    divider, fill_rounded,
    layout::Element,
    motion::{self, Tween},
    scrollbar::{self, Scrollbar},
    state::{Fade, Input, Rect},
    text_input::TextInput,
    theme::{self, Theme},
    turn, Assets,
};

pub const WIDTH: u32 = 220;
pub const PADDING: u32 = theme::PANEL_PADDING;
pub const GAP: u32 = theme::SPACE_XXS;
const ITEM_HEIGHT: u32 = theme::CONTROL;
const ITEM_INSET: u32 = theme::SPACE_S;
pub const SLIDE: f32 = 4.0;
const SEPARATOR: u32 = theme::SPACE_XS + theme::DIVIDER;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Next,
    Previous,
    Left,
    Right,
    Activate,
    Menu,
    Close,
    PageUp,
    PageDown,
    Home,
    End,
}

#[derive(Default)]
pub struct Response {
    pub redraw: bool,
    pub chosen: Option<usize>,
    pub close: bool,
    pub scrolled: Option<f32>,
}

#[derive(Clone, Copy)]
struct Turn {
    at: Tween,
    side: f32,
    height: u32,
}

pub struct Listing {
    pub items: Range<usize>,
    pub top: u32,
    pub bottom: u32,
    pub first: usize,
    pub count: usize,
}

#[derive(Clone, Copy)]
pub struct Paged {
    pub turn: turn::Turn,
    pub first: usize,
    pub area: Rect,
}

pub struct Popup {
    pub items: Vec<Button>,
    size: (u32, u32),
    focus: Option<usize>,
    panel: Option<Tween>,
    pub visible: Option<Rect>,
    pub field: Option<TextInput>,
    pub dividers: Vec<u32>,
    pub radius: u32,
    pub inset: u32,
    pub list: Option<Listing>,
    pub scrollbar: Scrollbar,
    pub leaving: Vec<Button>,
    pub fixed: Vec<Button>,
    pub paged: Option<Paged>,
    pub pointer: Option<(f64, f64)>,
    turn: Option<Turn>,
}

impl Popup {
    pub fn new(contents: Vec<Element>, assets: &mut Assets) -> Self {
        let items: Vec<_> = contents
            .into_iter()
            .enumerate()
            .map(|(i, content)| {
                let y = PADDING + i as u32 * (ITEM_HEIGHT + GAP);
                let mut item = Button::new(PADDING, y, content, &mut assets.text);
                item.place(Rect {
                    x: PADDING,
                    y,
                    width: WIDTH - 2 * PADDING,
                    height: ITEM_HEIGHT,
                });
                item.inset = ITEM_INSET;
                item
            })
            .collect();
        let count = items.len() as u32;
        let height = count * ITEM_HEIGHT + count.saturating_sub(1) * GAP;
        Self::placed(items, (WIDTH, height + 2 * PADDING))
    }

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
            radius: theme::RADIUS_PANEL,
            inset: theme::DIVIDER_INSET,
            list: None,
            scrollbar: Scrollbar::default(),
            leaving: Vec::new(),
            fixed: Vec::new(),
            paged: None,
            pointer: None,
            turn: None,
        }
    }

    pub fn separate(&mut self, before: usize) {
        let Some(top) = self.items.get(before).map(|item| item.area().y) else {
            return;
        };
        for item in &mut self.items[before..] {
            item.set_y(item.area().y + SEPARATOR);
        }
        self.dividers.push(top + (SEPARATOR - GAP) / 2);
        self.size.1 += SEPARATOR;
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    fn content_width(content: &Element, assets: &mut Assets) -> u32 {
        content.size(&mut assets.text).0 + 2 * theme::SPACE_S
    }

    pub fn fits(&self, content: &Element, assets: &mut Assets) -> bool {
        Self::content_width(content, assets) <= self.size.0
    }

    pub fn set_content(&mut self, content: Element, assets: &mut Assets) {
        let now = Instant::now();
        let width = Self::content_width(&content, assets);
        let width = width.min(self.size.0) as f32;
        match &mut self.panel {
            Some(panel) => panel.go(width, motion::QUICK, now),
            None => self.panel = Some(Tween::new(width)),
        }
        self.radius = theme::RADIUS;
        if let Some(item) = self.items.first_mut() {
            item.swap(content, now);
        }
    }

    pub fn handle(&mut self, input: Input) -> Response {
        let mut response = Response::default();
        match input {
            Input::At(x, y) => self.pointer = Some((x, y)),
            Input::Gone => self.pointer = None,
            Input::Press | Input::Release => {}
        }
        if matches!(input, Input::Press) {
            response.redraw |= self.focus.is_some();
            self.set_focus(None);
        }
        let mut input = input;
        if let Some(track) = self.track(0) {
            let reply = self.scrollbar.handle(input, track);
            response.redraw |= reply.redraw;
            response.scrolled = reply.to;
            if reply.taken {
                if !matches!(input, Input::At(..)) {
                    return response;
                }
                input = Input::Gone;
            }
        }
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
            Key::PageUp | Key::PageDown => {}
            Key::Home | Key::End => {
                let open = |item: &Button| !item.state.disabled;
                let end = if key == Key::Home {
                    self.items.iter().position(open)
                } else {
                    self.items.iter().rposition(open)
                };
                if end.is_some() {
                    self.set_focus(end);
                    response.redraw = true;
                }
            }
            _ if count > 0 => {
                let back = matches!(key, Key::Previous | Key::Left);
                let from = self.focus.unwrap_or(if back { 0 } else { count - 1 });
                let step = if back { count - 1 } else { 1 };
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

    fn drawn_height(&self, now: Instant) -> Option<u32> {
        let end = self.visible?.height;
        Some(self.turn.map_or(end, |turn| {
            let (start, end) = (turn.height as f32, end as f32);
            (start + (end - start) * turn.at.value(now)).round() as u32
        }))
    }

    pub fn turn_from(&mut self, old: &Popup, side: f32, now: Instant) {
        let (Some(new), Some(height)) = (self.visible, old.drawn_height(now)) else {
            return;
        };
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

    pub fn entry(&self) -> Option<usize> {
        let open = |item: &Button| !item.state.disabled;
        let calm = |item: &Button| {
            let destroys = item.warns || item.danger != Fade::at(false);
            open(item) && item.switch.is_none() && !destroys
        };
        let safe = self.items.iter().position(calm);
        safe.or_else(|| self.items.iter().position(open))
    }

    pub fn set_focus(&mut self, focus: Option<usize>) {
        self.focus = focus;
        if let Some(field) = &mut self.field {
            field.resting = focus.is_some();
        }
        for (i, item) in self.items.iter_mut().enumerate() {
            item.state.focused = focus == Some(i);
        }
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.panel.is_some_and(|panel| panel.animating(now))
            || self.scrollbar.animating(now)
            || self.turn.is_some_and(|turn| turn.at.animating(now))
            || self.items.iter().any(|item| item.animating(now))
            || self.fixed.iter().any(|heading| heading.animating(now))
            || self.paged.is_some_and(|paged| paged.turn.animating(now))
            || self.field.as_ref().is_some_and(|f| f.animating(now))
    }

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
        let (back, edge) = (theme.surface, theme.border);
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
        let mut lift = 0;
        if let (Some(_), Some(drawn)) = (turn, self.drawn_height(now)) {
            if toward > 0.0 {
                lift = panel.height as i32 - drawn as i32;
                panel.y = panel.y.saturating_add_signed(lift);
            }
            panel.height = drawn;
        }
        fill_rounded(canvas, panel, self.radius, back, scale);
        if self.panel.is_none() {
            match turn {
                None => {
                    self.paint_parts(canvas, theme, assets, panel, 0, scale, now);
                    self.paint_scrollbar(canvas, theme, panel, 0, scale, now);
                }
                Some(turn) => {
                    let (w, h) = (canvas.width(), canvas.height());
                    if let Some(mut layer) = Pixmap::new(w, h) {
                        fill_rounded(&mut layer.as_mut(), panel, self.radius, back, scale);
                        let lift = if turn.side == 0.0 { lift } else { 0 };
                        let target = &mut layer.as_mut();
                        self.paint_parts(target, theme, assets, panel, lift, scale, now);
                        self.paint_scrollbar(target, theme, panel, lift, scale, now);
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
            border(canvas, panel, self.radius, edge, scale);
        } else if let Some(mut layer) = Pixmap::new(shown * scale, height * scale) {
            let behind = Rect { x: 0, ..panel };
            fill_rounded(&mut layer.as_mut(), behind, self.radius, back, scale);
            for item in &self.items {
                item.paint(&mut layer.as_mut(), theme, assets, scale, now);
            }
            let (x, same) = ((panel.x * scale) as i32, Transform::identity());
            canvas.draw_pixmap(x, 0, layer.as_ref(), &PixmapPaint::default(), same, None);
            border(canvas, panel, self.radius, edge, scale);
        }
        if appear < 1.0 {
            fade_and_slide(
                canvas,
                appear,
                toward * SLIDE * (1.0 - appear) * scale as f32,
            );
        }
    }

    fn track(&self, lift: i32) -> Option<Rect> {
        let list = self.list.as_ref()?;
        let right = self
            .visible
            .map_or(self.size.0, |panel| panel.x + panel.width);
        Some(Rect {
            x: right - PADDING + 1,
            y: list.top.saturating_add_signed(lift),
            width: scrollbar::WIDTH,
            height: list.bottom.saturating_sub(list.top),
        })
    }

    fn paint_scrollbar(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        panel: Rect,
        lift: i32,
        scale: u32,
        now: Instant,
    ) {
        let Some(track) = self.track(lift) else {
            return;
        };
        let track = Rect {
            x: panel.x + panel.width - PADDING + 1,
            ..track
        };
        self.scrollbar.paint(canvas, theme, track, scale, now);
    }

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
        let paged = self.paged.filter(|paged| paged.turn.animating(now));
        let still = paged.map_or(self.fixed.len(), |paged| paged.first);
        for item in &self.fixed[..still] {
            item.paint(canvas, theme, assets, scale, now);
        }
        if let Some(Paged { turn, first, area }) = paged {
            turn.paint(canvas, area, theme.surface, scale, now, |layer| {
                for item in &self.fixed[first..] {
                    item.paint(layer, theme, assets, scale, now);
                }
            });
        }
        if let Some(field) = &self.field {
            field.paint(canvas, theme, assets, scale, now);
        }
        let scrolling = self
            .list
            .as_ref()
            .filter(|_| self.leaving.iter().any(|row| row.animating(now)));
        for (i, item) in self.items.iter().enumerate() {
            if scrolling.is_none_or(|list| !list.items.contains(&i)) {
                item.paint(canvas, theme, assets, scale, now);
            }
        }
        if let Some(list) = scrolling {
            self.paint_leaving(canvas, theme, assets, list, lift, scale, now);
        }
        for &y in &self.dividers {
            let inset = self.inset;
            let width = panel.width - 2 * inset;
            let y = y.saturating_add_signed(lift);
            divider(canvas, inset, y, width, false, theme.divider, scale);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_leaving(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        list: &Listing,
        lift: i32,
        scale: u32,
        now: Instant,
    ) {
        let Some(mut layer) = Pixmap::new(canvas.width(), canvas.height()) else {
            return;
        };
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
