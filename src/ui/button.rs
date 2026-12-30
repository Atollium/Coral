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
/// Side of a square icon button, as on the taskbar.
pub const TILE: u32 = 40;
const PADDING: u32 = 8;
const RADIUS: u32 = 10;
/// Space between neighboring buttons.
pub const SPACING: u32 = 4;
const MARK_HEIGHT: u32 = 3;

/// The line along the bottom of a button.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Mark {
    #[default]
    None,
    /// Short and gray.
    Running,
    /// Longer, in the accent color.
    Focused,
}

pub struct Button {
    pub state: State,
    pub mark: Mark,
    area: Rect,
    content: Element,
}

impl Button {
    pub fn new(x: u32, y: u32, content: Element, text: &mut Text) -> Self {
        let width = (content.size(text).0 + 2 * PADDING).max(HEIGHT);
        Self {
            state: State::default(),
            mark: Mark::None,
            area: Rect {
                x,
                y,
                width,
                height: HEIGHT,
            },
            content,
        }
    }

    /// A square button with a quiet active look.
    pub fn tile(x: u32, y: u32, content: Element) -> Self {
        let mut state = State::default();
        state.subtle = true;
        Self {
            state,
            mark: Mark::None,
            area: Rect {
                x,
                y,
                width: TILE,
                height: TILE,
            },
            content,
        }
    }

    pub fn area(&self) -> Rect {
        self.area
    }

    pub fn set_x(&mut self, x: u32) {
        self.area.x = x;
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
        let mark = match self.mark {
            Mark::None => None,
            Mark::Running => Some((6, theme.muted)),
            Mark::Focused => Some((16, theme.accent_text)),
        };
        if let Some((length, color)) = mark {
            // Inside the bottom edge, over the background.
            let line = Rect {
                x: area.x + (area.width - length) / 2,
                y: area.y + area.height - MARK_HEIGHT,
                width: length,
                height: MARK_HEIGHT,
            };
            fill_rounded(canvas, line, 1, color, scale);
        }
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
