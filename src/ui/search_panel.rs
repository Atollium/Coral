use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    border, fill_rounded,
    list::List,
    state::Rect,
    text_input::TextInput,
    theme::{self, Theme},
    Assets,
};

const RADIUS: u32 = theme::RADIUS_PANEL;
const WIDTH: u32 = 400;
const PADDING: u32 = theme::SPACE_XS;
const FIELD: u32 = theme::CONTROL_L;
const FOOTER: u32 = theme::CONTROL;
const ROWS: usize = 8;
const HINT: u32 = theme::CAPTION;

pub struct SearchPanel {
    pub input: TextInput,
    pub list: List,
    size: (u32, u32),
    hint: &'static str,
}

impl SearchPanel {
    pub fn new(placeholder: &'static str, hint: &'static str) -> Self {
        let width = WIDTH - 2 * PADDING;
        let input = TextInput::new(PADDING, PADDING, width, placeholder);
        let list = List::new(PADDING, FIELD + 3 * PADDING, width, ROWS);
        let height = FIELD + 4 * PADDING + list.height() + FOOTER;
        Self {
            input,
            list,
            size: (WIDTH, height),
            hint,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.input.animating(now) || self.list.animating(now)
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let (width, height) = self.size;
        let panel = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        fill_rounded(canvas, panel, RADIUS, theme.surface, scale);
        self.input.paint(canvas, theme, assets, scale, now);
        self.list.paint(canvas, theme, assets, scale, now);
        for y in [FIELD + 2 * PADDING - 1, height - FOOTER] {
            let line = Rect {
                x: 1,
                y,
                width: width - 2,
                height: 1,
            };
            fill_rounded(canvas, line, 0, theme.border, scale);
        }
        let line = assets.text.measure(self.hint, HINT).1;
        let top = height - FOOTER + (FOOTER - line) / 2;
        assets.text.draw(
            canvas,
            self.hint,
            HINT,
            scale,
            theme.muted,
            (PADDING + theme::SPACE_S) * scale,
            top * scale,
        );
        border(canvas, panel, RADIUS, theme.border, scale);
    }
}
