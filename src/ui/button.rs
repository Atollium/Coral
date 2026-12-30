//! A button around any element.

use resvg::tiny_skia::PixmapMut;

use super::{
    fill_rounded,
    layout::{Element, Style},
    state::{Input, Rect, Response, State},
    theme::Theme,
    Assets,
};

pub const HEIGHT: u32 = 36;
const PADDING: u32 = 8;
const RADIUS: u32 = 10;

pub struct Button {
    pub state: State,
    area: Rect,
    content: Element,
}

impl Button {
    pub fn new(x: u32, y: u32, content: Element) -> Self {
        let width = (content.size().0 + 2 * PADDING).max(HEIGHT);
        Self {
            state: State::default(),
            area: Rect {
                x,
                y,
                width,
                height: HEIGHT,
            },
            content,
        }
    }

    pub fn handle(&mut self, input: Input) -> Response {
        self.state.handle(self.area, input)
    }

    pub fn paint(&self, canvas: &mut PixmapMut, theme: &Theme, assets: &mut Assets, scale: u32) {
        let (background, color) = self.state.colors(theme);
        let area = self.area;
        if let Some(background) = background {
            fill_rounded(canvas, area, RADIUS, background, scale);
        }
        let (width, height) = self.content.size();
        let style = Style {
            color,
            filled: self.state.active,
            scale,
        };
        self.content.paint(
            canvas,
            assets,
            &style,
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
        );
    }
}
