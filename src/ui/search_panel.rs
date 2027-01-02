use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use super::{
    border, divider, fill_rounded, footer,
    icon::Icon,
    list::List,
    state::Rect,
    text_input::TextInput,
    theme::{self, Theme},
    turn::Turn,
    Assets,
};

const RADIUS: u32 = theme::RADIUS_PANEL;
pub const WIDTH: u32 = 368;
pub const PADDING: u32 = theme::PANEL_PADDING;
const FIELD: u32 = theme::CONTROL_L;
const LINE: u32 = FIELD + 2 * PADDING;
pub const TOP: u32 = LINE + theme::DIVIDER + PADDING;
const ROWS: usize = 9;
const FOOT: u32 = theme::DIVIDER + footer::HEIGHT + 2 * PADDING;

pub struct SearchPanel {
    pub input: TextInput,
    pub list: List,
    pub empty: (&'static str, &'static str),
    pub turn: Option<Turn>,
    size: (u32, u32),
    side: u32,
}

impl SearchPanel {
    pub fn new(placeholder: &'static str, side: u32) -> Self {
        let column = side + 2 * PADDING + theme::DIVIDER;
        let full = column + WIDTH;
        let width = full - 2 * PADDING;
        let mut input = TextInput::new(PADDING, PADDING, width, placeholder, Some(Icon::Search));
        input.bare = true;
        let list = List::new(column + PADDING, TOP, WIDTH - 2 * PADDING, ROWS);
        let height = TOP + list.height() + PADDING + FOOT;
        Self {
            input,
            list,
            empty: ("", ""),
            turn: None,
            size: (full, height),
            side,
        }
    }

    pub fn list_span(&self) -> (u32, u32) {
        let width = WIDTH - 2 * PADDING;
        (self.size.0 - PADDING - width, width)
    }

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
        self.input.animating(now)
            || self.list.animating(now)
            || self.turn.is_some_and(|turn| turn.animating(now))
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
        self.input.paint(canvas, theme, assets, scale, now);
        match self.turn.filter(|turn| turn.animating(now)) {
            None => self.paint_results(canvas, theme, assets, scale, now),
            Some(turn) => {
                let left = self.side + 2 * PADDING + theme::DIVIDER;
                let results = Rect {
                    x: left,
                    y: TOP,
                    width: width - left - theme::DIVIDER,
                    height: self.list.height(),
                };
                turn.paint(canvas, results, theme.surface, scale, now, |layer| {
                    self.paint_results(layer, theme, assets, scale, now);
                });
            }
        }
        for y in [LINE, height - FOOT] {
            divider(canvas, 1, y, width - 2, false, theme.divider, scale);
        }
        border(canvas, panel, RADIUS, theme.border, scale);
    }

    fn paint_results(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        self.list.paint(canvas, theme, assets, scale, now);
        if self.list.selected().is_none() {
            self.paint_empty(canvas, theme, assets, scale);
        }
    }

    fn paint_empty(&self, canvas: &mut PixmapMut, theme: &Theme, assets: &mut Assets, scale: u32) {
        let (left, span) = self.list_span();
        let (title, hint) = self.empty;
        let mut y = TOP + theme::CONTROL;
        for (line, style) in [(title, theme::BODY), (hint, theme::CAPTION_MUTED)] {
            let (width, height) = assets.text.measure(line, style);
            let x = (left + span.saturating_sub(width) / 2) * scale;
            let color = style.color(theme);
            assets
                .text
                .draw(canvas, line, style, scale, color, x, y * scale);
            y += height + theme::SPACE_XS;
        }
    }
}
