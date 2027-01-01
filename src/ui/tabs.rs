use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    button::{self, Button},
    divider, fill_rounded,
    icon::Icon,
    layout::{label, Element},
    motion::{self, Tween},
    state::{Input, Rect},
    theme::{self, Theme},
    Assets,
};

const TRACK_PADDING: u32 = theme::SPACE_XXS;
const LINE_LENGTH: u32 = 16;
const LINE_INSET: u32 = theme::SPACE_XXS;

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
                tab.state.subtle = true;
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

    pub fn row(width: u32, names: &[&str]) -> Self {
        let count = names.len() as u32;
        let gaps = count.saturating_sub(1) * theme::SPACE_XXS;
        let each = (width - 2 * theme::SPACE_S - gaps) / count;
        let buttons = (0..count)
            .zip(names)
            .map(|(index, &name)| {
                let area = Rect {
                    x: theme::SPACE_S + index * (each + theme::SPACE_XXS),
                    y: theme::SPACE_S,
                    width: each,
                    height: button::HEIGHT,
                };
                let mut tab = Button::sized(area, label(name));
                tab.state.on_surface = true;
                tab.state.subtle = true;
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
        for (index, tab) in self.buttons.iter_mut().enumerate() {
            tab.state.set_active(index == selected);
        }
        let next = (selected < self.buttons.len()).then_some(selected);
        if let Some(index) = next {
            match self.selected {
                Some(_) => self.slide.go(index as f32, motion::QUICK, Instant::now()),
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
            self.paint_track(canvas, theme, scale);
        }
        for tab in &self.buttons {
            tab.paint(canvas, theme, assets, scale, now);
        }
        if self.selected.is_some() {
            self.paint_line(canvas, theme, scale, now);
        }
    }

    fn line_beside(&self, area: Rect) -> Rect {
        if self.across {
            Rect {
                x: area.x + area.width.saturating_sub(LINE_LENGTH) / 2,
                y: area.y + area.height - theme::STROKE_TAB - LINE_INSET,
                width: LINE_LENGTH,
                height: theme::STROKE_TAB,
            }
        } else {
            Rect {
                x: area.x + LINE_INSET,
                y: area.y + area.height.saturating_sub(LINE_LENGTH) / 2,
                width: theme::STROKE_TAB,
                height: LINE_LENGTH,
            }
        }
    }

    fn paint_line(&self, canvas: &mut PixmapMut, theme: &Theme, scale: u32, now: Instant) {
        let at = self.slide.value(now).max(0.0);
        let from = self.buttons.get(at.floor() as usize);
        let to = self.buttons.get(at.ceil() as usize);
        let (Some(from), Some(to)) = (from, to) else {
            return;
        };
        let from = self.line_beside(from.area());
        let to = self.line_beside(to.area());
        let between = |start: u32, end: u32| {
            (start as f32 + (end as f32 - start as f32) * at.fract()).round() as u32
        };
        let line = Rect {
            x: between(from.x, to.x),
            y: between(from.y, to.y),
            ..from
        };
        fill_rounded(canvas, line, theme::STROKE_TAB / 2, theme.accent, scale);
    }

    fn paint_track(&self, canvas: &mut PixmapMut, theme: &Theme, scale: u32) {
        let (Some(first), Some(last)) = (self.buttons.first(), self.buttons.last()) else {
            return;
        };
        let (first, last) = (first.area(), last.area());
        let track = Rect {
            x: first.x - TRACK_PADDING,
            y: first.y - TRACK_PADDING,
            width: last.x + last.width - first.x + 2 * TRACK_PADDING,
            height: first.height + 2 * TRACK_PADDING,
        };
        let radius = theme::RADIUS + TRACK_PADDING;
        fill_rounded(canvas, track, radius, theme.bg, scale);
    }
}
