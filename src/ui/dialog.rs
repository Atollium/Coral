use std::time::Instant;

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use super::{
    button::Button,
    divider, fill_rounded,
    icon::Icon,
    layout::Element,
    motion::{self, Tween},
    popup::Key,
    state::{Input, Rect},
    tabs::Tabs,
    theme::{self, Theme},
    Assets,
};

const HEADER: u32 = theme::CONTROL_L;
const SIDEBAR: u32 = 136;
const PADDING: u32 = theme::SPACE_S;
const TURN: f32 = 16.0;

pub enum Picked {
    Idle,
    Redraw,
    Tab(usize),
    Item(usize),
    Close,
}

pub struct Dialog {
    size: (u32, u32),
    title: Button,
    close: Button,
    tabs: Tabs,
    tab_count: usize,
    tab: usize,
    notes: Vec<Button>,
    items: Vec<Button>,
    focus: Option<usize>,
    turned: Tween,
}

impl Dialog {
    pub fn new(title: &str, tabs: &[(Icon, &str)], size: (u32, u32)) -> Self {
        let mut heading = Button::sized(
            Rect {
                x: PADDING,
                y: theme::SPACE_XS,
                width: size.0 - 2 * PADDING - theme::CONTROL,
                height: theme::CONTROL,
            },
            Element::Title(title.into()),
        );
        heading.left = true;
        heading.state.subtle = true;
        heading.state.on_surface = true;
        let mut close = Button::sized(
            Rect {
                x: size.0 - PADDING - theme::CONTROL,
                y: theme::SPACE_XS,
                width: theme::CONTROL,
                height: theme::CONTROL,
            },
            Element::SmallIcon(Icon::Close),
        );
        close.state.subtle = true;
        close.state.on_surface = true;
        let mut side = Tabs::new(PADDING, HEADER + PADDING, SIDEBAR, &[tabs]);
        side.select(0);
        Self {
            size,
            title: heading,
            close,
            tabs: side,
            tab_count: tabs.len(),
            tab: 0,
            notes: Vec::new(),
            items: Vec::new(),
            focus: None,
            turned: Tween::new(1.0),
        }
    }

    pub fn content(&self) -> Rect {
        let x = PADDING + SIDEBAR + 2 * PADDING;
        let y = HEADER + PADDING;
        Rect {
            x,
            y,
            width: self.size.0.saturating_sub(x + PADDING),
            height: self.size.1.saturating_sub(y + PADDING),
        }
    }

    pub fn tab(&self) -> usize {
        self.tab
    }

    /// How far item `index` has faded into being chosen.
    pub fn chosen(&self, index: usize, now: Instant) -> f32 {
        self.items
            .get(index)
            .map_or(0.0, |item| item.state.active_level(now))
    }

    pub fn select(&mut self, tab: usize) {
        if tab != self.tab {
            self.turn();
        }
        self.tab = tab;
        self.tabs.select(tab);
    }

    pub fn turn(&mut self) {
        self.turned = Tween::new(0.0);
        self.turned.go(1.0, motion::SLOW, Instant::now());
        self.items.clear();
    }

    pub fn fill(&mut self, notes: Vec<Button>, mut items: Vec<Button>) {
        let now = Instant::now();
        for item in items.iter_mut().filter(|item| item.key.is_some()) {
            let same = |old: &&Button| old.key == item.key;
            if let Some(old) = self.items.iter().find(same) {
                item.carry(old, now);
                if old.shown_y(now) != item.area().y as f32 {
                    item.glide_from(old.shown_y(now), motion::SLOW, now);
                }
            }
        }
        for (item, old) in items.iter_mut().zip(&self.items) {
            if item.key.is_some() || old.key.is_some() {
                continue;
            }
            // Crossfades a button whose words changed.
            item.carry(old, now);
            if let (Some(new), Some(mut switch)) = (item.switch, old.switch) {
                switch.set(new == crate::ui::state::Fade::at(true), now);
                item.switch = Some(switch);
            }
        }
        for item in &mut items {
            item.state.on_surface = true;
        }
        // A line of text that changed rows slides there.
        let mut notes = notes;
        for note in &mut notes {
            if let Some(old) = self.notes.iter().find(|old| old.content == note.content) {
                if old.shown_y(now) != note.area().y as f32 {
                    note.glide_from(old.shown_y(now), motion::SLOW, now);
                }
            }
        }
        self.notes = notes;
        self.items = items;
        self.set_focus(self.focus);
    }

    /// Keeps keyboard focus on an item that has changed places.
    pub fn follow(&mut self, item: usize) {
        if self.focus.is_some() {
            self.set_focus(Some(self.tab_count + item));
        }
    }

    fn set_focus(&mut self, focus: Option<usize>) {
        self.focus = focus;
        let item = focus.and_then(|at| at.checked_sub(self.tab_count));
        self.tabs.focus(focus.filter(|&at| at < self.tab_count));
        for (index, button) in self.items.iter_mut().enumerate() {
            button.state.focused = item == Some(index);
        }
        self.close.state.focused = item == Some(self.items.len());
    }

    pub fn handle(&mut self, input: Input) -> Picked {
        let mut redraw = false;
        if matches!(input, Input::Press) {
            redraw = self.focus.is_some();
            self.set_focus(None);
        }
        let close = self.close.handle(input);
        if close.clicked {
            return Picked::Close;
        }
        let (tabs_changed, tab) = self.tabs.handle(input);
        if let Some(tab) = tab {
            return Picked::Tab(tab);
        }
        redraw |= close.redraw | tabs_changed;
        for (index, item) in self.items.iter_mut().enumerate() {
            let response = item.handle(input);
            if response.clicked {
                return Picked::Item(index);
            }
            redraw |= response.redraw;
        }
        if redraw {
            Picked::Redraw
        } else {
            Picked::Idle
        }
    }

    pub fn key(&mut self, key: Key) -> Picked {
        let stops = self.tab_count + self.items.len() + 1;
        match key {
            Key::Close => Picked::Close,
            Key::Next | Key::Right => {
                self.set_focus(Some(self.focus.map_or(0, |at| (at + 1) % stops)));
                Picked::Redraw
            }
            Key::Previous | Key::Left => {
                let back = self.focus.map_or(stops - 1, |at| (at + stops - 1) % stops);
                self.set_focus(Some(back));
                Picked::Redraw
            }
            Key::PageDown => Picked::Tab((self.tab + 1) % self.tab_count),
            Key::PageUp => Picked::Tab((self.tab + self.tab_count - 1) % self.tab_count),
            Key::Activate => self.activate(),
            _ => Picked::Idle,
        }
    }

    fn activate(&self) -> Picked {
        let Some(at) = self.focus else {
            return Picked::Idle;
        };
        match at.checked_sub(self.tab_count) {
            None => Picked::Tab(at),
            Some(item) if item < self.items.len() => Picked::Item(item),
            Some(_) => Picked::Close,
        }
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.tabs.animating(now)
            || self.turned.animating(now)
            || self.close.animating(now)
            || self
                .items
                .iter()
                .chain(&self.notes)
                .any(|item| item.animating(now))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
        under: impl FnOnce(&mut PixmapMut, &mut Assets),
        over: impl FnOnce(&mut PixmapMut, &mut Assets),
    ) {
        let whole = Rect {
            x: 0,
            y: 0,
            width: canvas.width() / scale,
            height: canvas.height() / scale,
        };
        fill_rounded(canvas, whole, 0, theme.surface, scale);
        let Some(mut page) = Pixmap::new(canvas.width(), canvas.height()) else {
            return;
        };
        let mut layer = page.as_mut();
        // Text needs opaque pixels under it, or every glyph gets a black box.
        fill_rounded(&mut layer, whole, 0, theme.surface, scale);
        under(&mut layer, assets);
        for button in self.notes.iter().chain(&self.items) {
            button.paint(&mut layer, theme, assets, scale, now);
        }
        over(&mut layer, assets);
        let turned = self.turned.value(now).clamp(0.0, 1.0);
        let paint = PixmapPaint {
            opacity: turned,
            ..PixmapPaint::default()
        };
        let down = (TURN * (1.0 - turned) * scale as f32).round() as i32;
        canvas.draw_pixmap(0, down, page.as_ref(), &paint, Transform::identity(), None);
        divider(canvas, 0, HEADER, whole.width, false, theme.divider, scale);
        let side = PADDING + SIDEBAR + PADDING;
        let below = whole.height.saturating_sub(HEADER);
        divider(canvas, side, HEADER, below, true, theme.divider, scale);
        self.tabs.paint(canvas, theme, assets, scale, now);
        for button in [&self.title, &self.close] {
            button.paint(canvas, theme, assets, scale, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::Accent;

    #[test]
    fn page_text_leaves_no_black_boxes() {
        let (width, height) = (400, 200);
        let mut dialog = Dialog::new("Settings", &[(Icon::Gear, "About")], (width, height));
        let note = Button::sized(dialog.content(), Element::Caption("Coral".into()));
        dialog.fill(vec![note], Vec::new());
        let mut data = vec![0; (width * height * 4) as usize];
        let mut canvas = PixmapMut::from_bytes(&mut data, width, height).unwrap();
        let theme = Theme::light(Accent::Blue);
        let mut assets = Assets::default();
        let now = Instant::now();
        dialog.paint(
            &mut canvas,
            &theme,
            &mut assets,
            1,
            now,
            |_, _| {},
            |_, _| {},
        );
        assert!(data.as_chunks::<4>().0.iter().all(|p| p[..3] != [0, 0, 0]));
    }
}
