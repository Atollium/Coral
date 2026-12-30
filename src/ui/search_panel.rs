use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    border, divider, fill_rounded,
    icon::Icon,
    list::List,
    state::Rect,
    text_input::TextInput,
    theme::{self, Theme},
    Assets,
};

const RADIUS: u32 = theme::RADIUS_PANEL;
const WIDTH: u32 = 400;
pub const PADDING: u32 = theme::SPACE_S;
const FIELD: u32 = theme::CONTROL_L;
const ROWS: usize = 8;

pub struct SearchPanel {
    pub input: TextInput,
    pub list: List,
    size: (u32, u32),
    side: u32,
}

impl SearchPanel {
    /// `side` is the width of a column left of the list.
    pub fn new(placeholder: &'static str, side: u32) -> Self {
        // A column beside the list has a divider, with the same space each side.
        let column = side + 2 * PADDING + theme::DIVIDER;
        let full = column + WIDTH;
        let width = full - 2 * PADDING;
        let input = TextInput::new(PADDING, PADDING, width, placeholder, Some(Icon::Search));
        let list = List::new(
            column + PADDING,
            FIELD + 3 * PADDING,
            WIDTH - 2 * PADDING,
            ROWS,
        );
        let height = FIELD + 4 * PADDING + list.height();
        Self {
            input,
            list,
            size: (full, height),
            side,
        }
    }

    /// The left edge and width of the list.
    pub fn list_span(&self) -> (u32, u32) {
        let width = WIDTH - 2 * PADDING;
        (self.size.0 - PADDING - width, width)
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
        divider(
            canvas,
            self.side + 2 * PADDING,
            FIELD + 2 * PADDING,
            height - (FIELD + 2 * PADDING) - 1,
            true,
            theme.border,
            scale,
        );
        self.input.paint(canvas, theme, assets, scale, now);
        self.list.paint(canvas, theme, assets, scale, now);
        let across = FIELD + 2 * PADDING - 1;
        divider(canvas, 1, across, width - 2, false, theme.border, scale);
        border(canvas, panel, RADIUS, theme.border, scale);
    }
}
