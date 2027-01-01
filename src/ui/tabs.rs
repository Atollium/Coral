use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    border,
    button::{self, Button},
    divider,
    icon::Icon,
    layout::{label, Element},
    state::{mix, Input, Rect},
    theme::{self, Theme},
    Assets,
};

pub struct Tabs {
    buttons: Vec<Button>,
    dividers: Vec<Rect>,
    top: u32,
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
            tab.cursor.set(index == selected && !tab.state.tinted, now);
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
        self.buttons.iter().any(|tab| tab.animating(now))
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
        for tab in &self.buttons {
            tab.paint(canvas, theme, assets, scale, now);
            if tab.state.tinted && !tab.state.focused {
                let color = mix(theme.divider, theme.tint, tab.state.active_level(now));
                border(canvas, tab.area(), theme::RADIUS, color, scale);
            }
        }
    }
}
