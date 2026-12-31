use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    button::{self, Button},
    divider,
    icon::Icon,
    layout::{label, Element},
    state::{Input, Rect},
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
        for (i, group) in groups.iter().enumerate() {
            if i > 0 {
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

    pub fn row(width: u32, names: &[&str]) -> Self {
        let count = names.len() as u32;
        let gaps = count.saturating_sub(1) * theme::SPACE_XXS;
        let each = (width - 2 * theme::PANEL_PADDING - gaps) / count;
        let buttons = (0..count)
            .zip(names)
            .map(|(i, name)| {
                let area = Rect {
                    x: theme::PANEL_PADDING + i * (each + theme::SPACE_XXS),
                    y: theme::PANEL_PADDING,
                    width: each,
                    height: button::HEIGHT,
                };
                let mut tab = Button::sized(area, label(name));
                tab.left = true;
                tab.state.on_surface = true;
                tab.state.row = true;
                tab
            })
            .collect();
        let line = Rect {
            x: theme::DIVIDER_INSET,
            y: theme::PANEL_PADDING + button::HEIGHT + theme::SPACE_XS,
            width: width - 2 * theme::DIVIDER_INSET,
            height: theme::DIVIDER,
        };
        let mut tabs = Self {
            buttons,
            dividers: vec![line],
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

    pub fn focus(&mut self, index: Option<usize>) {
        for (i, tab) in self.buttons.iter_mut().enumerate() {
            tab.state.focused = index == Some(i);
        }
    }

    pub fn select(&mut self, selected: usize) {
        let now = Instant::now();
        for (i, tab) in self.buttons.iter_mut().enumerate() {
            tab.state.set_active(i == selected);
            tab.cursor.set(i == selected, now);
        }
    }

    pub fn handle(&mut self, input: Input) -> (bool, Option<usize>) {
        let mut redraw = false;
        let mut chosen = None;
        for (i, tab) in self.buttons.iter_mut().enumerate() {
            let response = tab.handle(input);
            redraw |= response.redraw;
            if response.clicked {
                chosen = Some(i);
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
        }
    }
}
