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

const MARK_WIDTH: u32 = 16;

pub struct Tabs {
    buttons: Vec<Button>,
    dividers: Vec<Rect>,
    top: u32,
    mark: Option<Tween>,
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
            mark: None,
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
                tab.state.tinted = true;
                tab
            })
            .collect();
        let mut tabs = Self {
            buttons,
            dividers: Vec::new(),
            top: 0,
            mark: None,
        };
        tabs.mark = tabs.mark_at(0).map(Tween::new);
        tabs.select(0);
        tabs
    }

    fn mark_at(&self, index: usize) -> Option<f32> {
        let area = self.buttons.get(index)?.area();
        Some((area.x + area.width.saturating_sub(MARK_WIDTH) / 2) as f32)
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
        let to = self.mark_at(selected);
        if let Some((mark, to)) = self.mark.as_mut().zip(to) {
            mark.go(to, motion::SLOW, now);
        }
        let marked = self.mark.is_some();
        for (index, tab) in self.buttons.iter_mut().enumerate() {
            tab.state.set_active(index == selected);
            tab.cursor.set(index == selected && !marked, now);
        }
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
        self.mark.is_some_and(|mark| mark.animating(now))
            || self.buttons.iter().any(|tab| tab.animating(now))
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
        if let Some((mark, tab)) = self.mark.zip(self.buttons.first()) {
            let area = tab.area();
            let inset = area.width.saturating_sub(MARK_WIDTH) / 2;
            let pill = Rect {
                x: (mark.value(now).round() as u32).saturating_sub(inset),
                ..area
            };
            fill_rounded(canvas, pill, theme::RADIUS, theme.tint, scale);
        }
        for tab in &self.buttons {
            tab.paint(canvas, theme, assets, scale, now);
        }
    }
}
