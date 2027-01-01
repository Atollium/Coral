use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    button::{self, Button},
    divider, fill_rounded,
    icon::Icon,
    layout::{label, Element},
    state::{Input, Rect},
    theme::{self, Theme},
    Assets,
};

const TRACK_PADDING: u32 = theme::SPACE_XXS;

pub struct Tabs {
    buttons: Vec<Button>,
    dividers: Vec<Rect>,
    top: u32,
    across: bool,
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
        if self.across {
            self.paint_track(canvas, theme, scale);
        }
        for tab in &self.buttons {
            tab.paint(canvas, theme, assets, scale, now);
        }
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
