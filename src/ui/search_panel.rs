use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    border, divider, fill_rounded, footer,
    icon::Icon,
    list::List,
    popup::{title, HEADER},
    state::Rect,
    text_input::TextInput,
    theme::{self, Theme},
    Assets,
};

const RADIUS: u32 = theme::RADIUS_PANEL;
/// Width of the list and the space around it.
const WIDTH: u32 = 367;
pub const PADDING: u32 = theme::PANEL_PADDING;
const FIELD: u32 = theme::CONTROL_L;
/// The line under the search field, which sits below the header.
const LINE: u32 = HEADER + FIELD;
/// Where the column and the list start, below that line.
pub const TOP: u32 = LINE + theme::DIVIDER + PADDING;
const ROWS: usize = 9;
/// The line above the footer, and the footer with space around it.
const FOOT: u32 = theme::DIVIDER + footer::HEIGHT + 2 * PADDING;

pub struct SearchPanel {
    /// Shown in the header.
    name: &'static str,
    pub input: TextInput,
    pub list: List,
    size: (u32, u32),
    side: u32,
}

impl SearchPanel {
    /// `side` is the width of a column left of the list.
    pub fn new(name: &'static str, placeholder: &'static str, side: u32) -> Self {
        // A column beside the list has a divider, with the same space each side.
        let column = side + 2 * PADDING + theme::DIVIDER;
        let full = column + WIDTH;
        let width = full - 2 * PADDING;
        let mut input = TextInput::new(PADDING, HEADER, width, placeholder, Some(Icon::Search));
        input.bare = true;
        let list = List::new(column + PADDING, TOP, WIDTH - 2 * PADDING, ROWS);
        let height = TOP + list.height() + PADDING + FOOT;
        Self {
            name,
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

    /// The left edge, top and width of the row kept for a footer.
    pub fn footer_span(&self) -> (u32, u32, u32) {
        let (width, height) = self.size;
        (
            PADDING,
            height - PADDING - footer::HEIGHT,
            width - 2 * PADDING,
        )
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
            LINE + theme::DIVIDER,
            height - FOOT - LINE - theme::DIVIDER,
            true,
            theme.divider,
            scale,
        );
        title(canvas, theme, assets, panel, self.name, scale);
        self.input.paint(canvas, theme, assets, scale, now);
        self.list.paint(canvas, theme, assets, scale, now);
        for y in [LINE, height - FOOT] {
            divider(canvas, 1, y, width - 2, false, theme.divider, scale);
        }
        border(canvas, panel, RADIUS, theme.border, scale);
    }
}
