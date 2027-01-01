use resvg::tiny_skia::PixmapMut;

use super::{
    border, fill_rounded, motion,
    state::{mix, Rect},
    theme::{self, Theme},
};

const WIDTH: u32 = 32;
const HEIGHT: u32 = 20;
const KNOB: u32 = 14;
const INSET: u32 = (HEIGHT - KNOB) / 2;

pub fn paint(
    canvas: &mut PixmapMut,
    theme: &Theme,
    row: Rect,
    (level, disabled): (f32, bool),
    scale: u32,
) {
    let level = motion::STATE.ease(level);
    let track = Rect {
        x: row.x + row.width.saturating_sub(WIDTH + theme::SPACE_S),
        y: row.y + row.height.saturating_sub(HEIGHT) / 2,
        width: WIDTH,
        height: HEIGHT,
    };
    let (fill, rim, knob_off, knob_on) = if disabled {
        (theme.divider, theme.divider, theme.border, theme.border)
    } else {
        (theme.accent, theme.outline, theme.outline, theme.on_accent)
    };
    fill_rounded(
        canvas,
        track,
        HEIGHT / 2,
        mix(theme.surface, fill, level),
        scale,
    );
    if level < 1.0 {
        let edge = mix(rim, fill, level);
        border(canvas, track, HEIGHT / 2, edge, scale);
    }
    let travel = (WIDTH - KNOB - 2 * INSET) as f32;
    let knob = Rect {
        x: track.x + INSET + (travel * level).round() as u32,
        y: track.y + INSET,
        width: KNOB,
        height: KNOB,
    };
    let color = mix(knob_off, knob_on, level);
    fill_rounded(canvas, knob, KNOB / 2, color, scale);
}
