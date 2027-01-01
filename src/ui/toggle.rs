use resvg::tiny_skia::PixmapMut;

use super::{
    border, fill_rounded, glow, motion,
    state::{mix, Rect},
    theme::{self, Theme},
    Glow,
};

const WIDTH: u32 = 32;
const HEIGHT: u32 = 20;
const KNOB: u32 = 14;
const GLOW_STRENGTH: f32 = 0.25;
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
    let (fill, knob_off, knob_on) = if disabled {
        (theme.hover, theme.divider, theme.divider)
    } else {
        (theme.accent_fill, theme.muted, theme.on_fill)
    };
    if !disabled && level > 0.0 {
        let shadow = Glow {
            offset: 3.0,
            blur: 12.0,
            spread: 0.0,
            strength: GLOW_STRENGTH * level,
        };
        glow(canvas, track, theme.glow, shadow, scale);
    }
    fill_rounded(canvas, track, HEIGHT / 2, theme.divider, scale);
    let hollow = Rect {
        x: track.x + theme::DIVIDER,
        y: track.y + theme::DIVIDER,
        width: WIDTH - 2 * theme::DIVIDER,
        height: HEIGHT - 2 * theme::DIVIDER,
    };
    let inner = HEIGHT / 2 - theme::DIVIDER;
    fill_rounded(canvas, hollow, inner, theme.group, scale);
    if level > 0.0 {
        let filled = Rect {
            width: HEIGHT + ((WIDTH - HEIGHT) as f32 * level).round() as u32,
            ..track
        };
        let color = mix(theme.group, fill, level);
        fill_rounded(canvas, filled, HEIGHT / 2, color, scale);
        if !disabled {
            let shine = mix(color, theme.highlight, 0.12 * level);
            border(canvas, filled, HEIGHT / 2, shine, scale);
        }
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
