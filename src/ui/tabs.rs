use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    button::{self, Button},
    divider, fill_rounded, glow,
    icon::Icon,
    layout::{label, Element},
    motion::{self, Tween},
    state::{Input, Rect},
    theme::{self, Theme},
    Assets, Glow,
};

const LINE_HEIGHT: u32 = 3;
const LINE_INSET: u32 = 9;
const PILL_HEIGHT: u32 = 16;
const LINE_GLOW: Glow = Glow {
    offset: -8.0,
    blur: 20.0,
    spread: 2.0,
    strength: 0.6,
};
const PILL_GLOW: Glow = Glow {
    offset: 0.0,
    blur: 12.0,
    spread: 1.0,
    strength: 0.6,
};

pub struct Tabs {
    buttons: Vec<Button>,
    dividers: Vec<Rect>,
    top: u32,
    across: bool,
    selected: Option<usize>,
    slide: Tween,
}

impl Tabs {
    pub fn new(x: u32, y: u32, width: u32, groups: &[&[(Icon, &str)]]) -> Self {
        let mut buttons = Vec::new();
        let mut dividers = Vec::new();
        let mut top = y;
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                top += theme::SPACE_XXS;
                dividers.push(Rect {
                    x,
                    y: top,
                    width,
                    height: theme::DIVIDER,
                });
                top += theme::DIVIDER + theme::SPACE_XS;
            }
            for &(name, text) in *group {
                let area = Rect {
                    x,
                    y: top,
                    width,
                    height: button::HEIGHT,
                };
                let content = Element::Row(vec![Element::SmallIcon(name), label(text)]);
                let mut tab = Button::sized(area, content);
                tab.left = true;
                tab.state.on_surface = true;
                tab.state.row = true;
                buttons.push(tab);
                top += button::HEIGHT + theme::SPACE_XXS;
            }
        }
        Self {
            buttons,
            dividers,
            top: 0,
            across: false,
            selected: None,
            slide: Tween::new(0.0),
        }
    }

    pub fn row(width: u32, names: &[(Icon, &str)]) -> Self {
        let count = names.len() as u32;
        let gaps = count.saturating_sub(1) * theme::SPACE_XXS;
        let each = (width - 2 * theme::SHEET_EDGE - gaps) / count;
        let buttons = (0..count)
            .zip(names)
            .map(|(index, &(symbol, name))| {
                let area = Rect {
                    x: theme::SHEET_EDGE + index * (each + theme::SPACE_XXS),
                    y: theme::SHEET_EDGE,
                    width: each,
                    height: button::HEIGHT,
                };
                let content = Element::Row(vec![Element::SmallIcon(symbol), label(name)]);
                let mut tab = Button::sized(area, content);
                tab.state.on_surface = true;
                tab.state.row = true;
                tab.bare = true;
                tab
            })
            .collect();
        let mut tabs = Self {
            buttons,
            dividers: Vec::new(),
            top: 0,
            across: true,
            selected: None,
            slide: Tween::new(0.0),
        };
        tabs.select(0);
        tabs
    }

    pub fn move_to(&mut self, top: u32) {
        for tab in &mut self.buttons {
            tab.set_y(tab.area().y - self.top + top);
        }
        for line in &mut self.dividers {
            line.y = line.y - self.top + top;
        }
        self.top = top;
    }

    pub fn focus(&mut self, selected_tab: Option<usize>) {
        for (index, tab) in self.buttons.iter_mut().enumerate() {
            tab.state.focused = Some(index) == selected_tab;
        }
    }

    pub fn select(&mut self, selected: usize) {
        let now = Instant::now();
        for (index, tab) in self.buttons.iter_mut().enumerate() {
            tab.state.set_active(index == selected);
        }
        let next = (selected < self.buttons.len()).then_some(selected);
        if let Some(index) = next {
            match self.selected {
                Some(_) => self.slide.go(index as f32, motion::SLOW, now),
                None => self.slide = Tween::new(index as f32),
            }
        }
        self.selected = next;
    }

    pub fn handle(&mut self, input: Input) -> (bool, Option<usize>) {
        let mut redraw = false;
        let mut chosen = None;
        for (index, tab) in self.buttons.iter_mut().enumerate() {
            let response = tab.handle(input);
            redraw |= response.redraw;
            if response.clicked {
                chosen = Some(index);
            }
        }
        (redraw, chosen)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.slide.animating(now) || self.buttons.iter().any(|tab| tab.animating(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        for line in &self.dividers {
            divider(
                canvas,
                line.x,
                line.y,
                line.width,
                false,
                theme.divider,
                scale,
            );
        }
        if self.across {
            self.paint_rail(canvas, theme, scale);
        }
        for tab in &self.buttons {
            tab.paint(canvas, theme, assets, scale, now);
        }
        self.paint_marker(canvas, theme, scale, now);
    }

    fn paint_rail(&self, canvas: &mut PixmapMut, theme: &Theme, scale: u32) {
        let (Some(first), Some(last)) = (self.buttons.first(), self.buttons.last()) else {
            return;
        };
        let (first, last) = (first.area(), last.area());
        let x = first.x + LINE_INSET;
        let length = (last.x + last.width).saturating_sub(x + LINE_INSET);
        let y = first.y + first.height - theme::DIVIDER;
        divider(canvas, x, y, length, false, theme.divider, scale);
    }

    fn paint_marker(&self, canvas: &mut PixmapMut, theme: &Theme, scale: u32, now: Instant) {
        if self.selected.is_none() {
            return;
        }
        let at = self.slide.value(now).max(0.0);
        let from = self.buttons.get(at.floor() as usize);
        let to = self.buttons.get(at.ceil() as usize);
        let (Some(from), Some(to)) = (from, to) else {
            return;
        };
        let (from, to) = (from.area(), to.area());
        let between = |start: u32, end: u32| {
            (start as f32 + (end as f32 - start as f32) * at.fract()).round() as u32
        };
        let (x, y) = (between(from.x, to.x), between(from.y, to.y));
        let (marker, shadow, radius) = if self.across {
            let line = Rect {
                x: x + LINE_INSET,
                y: y + from.height - LINE_HEIGHT,
                width: from.width.saturating_sub(2 * LINE_INSET),
                height: LINE_HEIGHT,
            };
            (line, LINE_GLOW, 0)
        } else {
            let pill = Rect {
                x,
                y: y + from.height.saturating_sub(PILL_HEIGHT) / 2,
                width: theme::STROKE_MARK,
                height: PILL_HEIGHT,
            };
            (pill, PILL_GLOW, theme::RADIUS_MARK)
        };
        glow(canvas, marker, theme.accent_text, shadow, scale);
        fill_rounded(canvas, marker, radius, theme.accent_text, scale);
    }
}
