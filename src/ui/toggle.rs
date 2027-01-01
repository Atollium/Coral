use resvg::tiny_skia::PixmapMut;

use super::{
    fill_rounded,
    state::{mix, Rect},
    theme::{self, Theme},
};

const WIDTH: u32 = 28;
const HEIGHT: u32 = theme::ICON_S;
const INSET: u32 = theme::SPACE_XXS;
const KNOB: u32 = HEIGHT - 2 * INSET;

pub fn paint(
    canvas: &mut PixmapMut,
    theme: &Theme,
    row: Rect,
    (level, disabled): (f32, bool),
    scale: u32,
) {
    let track = Rect {
        x: row.x + row.width.saturating_sub(WIDTH + theme::SPACE_S),
        y: row.y + row.height.saturating_sub(HEIGHT) / 2,
        width: WIDTH,
        height: HEIGHT,
    };
    let (off, on, knob_off, knob_on) = if disabled {
        (theme.hover, theme.hover, theme.divider, theme.divider)
    } else {
        (
            theme.divider,
            theme.accent_text,
            theme.muted,
            theme.on_accent_line,
        )
    };
    let color = mix(off, on, level);
    fill_rounded(canvas, track, theme::RADIUS, color, scale);
    let travel = (WIDTH - KNOB - 2 * INSET) as f32;
    let knob = Rect {
        x: track.x + INSET + (travel * level).round() as u32,
        y: track.y + INSET,
        width: KNOB,
        height: KNOB,
    };
    let color = mix(knob_off, knob_on, level);
    fill_rounded(canvas, knob, theme::RADIUS, color, scale);
}
