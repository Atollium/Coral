//! A column of tabs, one of which is selected.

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
    /// Where the lines between groups go.
    dividers: Vec<Rect>,
}

impl Tabs {
    /// Each group of tabs is set apart from the one above by a line.
    pub fn new(x: u32, y: u32, width: u32, groups: &[&[(Icon, &str)]]) -> Self {
        let mut buttons = Vec::new();
        let mut dividers = Vec::new();
        let mut top = y;
        for (i, group) in groups.iter().enumerate() {
            if i > 0 {
                // `top` is already `SPACE_XXS` below the last tab.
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
                // A quiet fill. The accent is only the line beside it.
                tab.state.row = true;
                buttons.push(tab);
                top += button::HEIGHT + theme::SPACE_XXS;
            }
        }
        Self { buttons, dividers }
    }

    pub fn select(&mut self, selected: usize) {
        let now = Instant::now();
        for (i, tab) in self.buttons.iter_mut().enumerate() {
            tab.state.set_active(i == selected);
            tab.cursor.set(i == selected, now);
        }
    }

    /// Whether to redraw, and the tab that was clicked.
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
