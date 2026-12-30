//! A button around any element.

use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    fill_rounded,
    layout::{Element, Style},
    ring,
    state::{Input, Rect, Response, State},
    text::Text,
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
    pub fn new(x: u32, y: u32, content: Element, text: &mut Text) -> Self {
        let width = (content.size(text).0 + 2 * PADDING).max(HEIGHT);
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

    pub fn area(&self) -> Rect {
        self.area
    }

    /// Stretches the button, keeping its content centered.
    pub fn set_width(&mut self, width: u32) {
        self.area.width = width;
    }

    pub fn handle(&mut self, input: Input) -> Response {
        self.state.handle(self.area, input)
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let (background, color) = self.state.colors(theme, now);
        let area = self.area;
        if let Some(background) = background {
            fill_rounded(canvas, area, RADIUS, background, scale);
        }
        let (width, height) = self.content.size(&mut assets.text);
        let style = Style {
            color,
            fill: self.state.active_level(now),
            scale,
        };
        self.content.paint(
            canvas,
            assets,
            &style,
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
        );
        if self.state.focused {
            // An accent ring would vanish on an accent fill.
            let color = if self.state.active() {
                theme.text
            } else {
                theme.accent_text
            };
            ring(canvas, area, RADIUS, color, scale);
        }
    }
}
