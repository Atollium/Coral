use std::time::Instant;

use resvg::tiny_skia::PixmapMut;

use crate::ui::{
    faded,
    icon::Icon,
    layout::{Element, Style},
    motion::{self, Tween},
    state::{mix, Fade},
    text::Text,
    theme::{self, Theme},
    Assets,
};

const ICON_SPAN: u32 = theme::ICON_XS + theme::SPACE_XS;
const GAP: u32 = theme::SPACE_S + theme::SPACE_XS;

#[derive(Clone, Copy)]
pub enum Beside {
    Before(u32),
    After(u32),
}

pub struct Readout {
    pub symbol: Icon,
    pub time: String,
    pub running: bool,
    pub done: bool,
}

#[derive(Default)]
struct Line {
    symbol: Option<Icon>,
    time: String,
    shown: Fade,
    running: Fade,
    done: Fade,
    y: Tween,
    present: bool,
}

impl Line {
    fn update(&mut self, readout: Option<&Readout>, y: u32, now: Instant) {
        let Some(readout) = readout else {
            self.shown.set(false, now);
            self.present = false;
            return;
        };
        if self.present {
            self.y.go(y as f32, motion::SLOW, now);
        } else {
            self.y = Tween::new(y as f32);
            self.time.clear();
            self.done = Fade::default();
        }
        self.symbol = Some(readout.symbol);
        self.time.clone_from(&readout.time);
        self.running.set(readout.running, now);
        self.done.set(readout.done, now);
        self.shown.set(true, now);
        self.present = true;
    }

    fn animating(&self, now: Instant) -> bool {
        self.shown.animating(now)
            || self.running.animating(now)
            || self.done.animating(now)
            || self.y.animating(now)
    }
}

#[derive(Default)]
pub struct Meters {
    lines: [Line; 2],
    width: Tween,
    content_width: u32,
}

fn steadied(time: &str) -> String {
    let steady = |c: char| if c.is_ascii_digit() { '0' } else { c };
    time.chars().map(steady).collect()
}

impl Meters {
    pub fn update(&mut self, readouts: [Option<Readout>; 2], text: &mut Text) {
        let now = Instant::now();
        let widest = readouts
            .iter()
            .flatten()
            .map(|readout| text.measure(&steadied(&readout.time), theme::CAPTION).0)
            .max();
        if let Some(time) = widest {
            self.content_width = ICON_SPAN + time;
        }
        let width = widest.map_or(0, |_| self.content_width + GAP);
        self.width.go(width as f32, motion::SLOW, now);

        let height = text.measure("", theme::CAPTION).1;
        let count = readouts.iter().flatten().count() as u32;
        let mut y = theme::BAR_HEIGHT.saturating_sub(count * height) / 2;
        for (line, readout) in self.lines.iter_mut().zip(&readouts) {
            line.update(readout.as_ref(), y, now);
            if readout.is_some() {
                y += height;
            }
        }
    }

    pub fn width(&self, now: Instant) -> u32 {
        self.width.value(now).round() as u32
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.width.animating(now) || self.lines.iter().any(|line| line.animating(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        beside: Beside,
        presence: f32,
        now: Instant,
    ) {
        let x = match beside {
            Beside::Before(edge) => edge.saturating_sub(self.content_width + GAP),
            Beside::After(edge) => edge + GAP,
        };
        let full = (self.content_width + GAP) as f32;
        let room = (self.width.value(now) / full).min(1.0);
        let height = assets.text.measure("", theme::CAPTION).1;
        for line in &self.lines {
            let level = line.shown.level(now);
            let shown = if line.present { level * room } else { level };
            let opacity = shown * presence;
            let Some(symbol) = line.symbol.filter(|_| opacity > 0.0) else {
                continue;
            };
            let running = line.running.level(now);
            let done = line.done.level(now);
            let mark = mix(mix(theme.muted, theme.accent, running), theme.danger, done);
            let words = mix(mix(theme.muted, theme.text, running), theme.danger, done);
            let style = Style {
                color: mark,
                symbol: mark,
                muted: theme.muted,
                line: theme.divider,
                shade: theme.hover,
                danger: theme.danger,
                fill: 0.0,
                scale,
                zoom: 1.0,
                opacity,
            };
            let y = line.y.value(now).round() as u32;
            let symbol_y = y + height.saturating_sub(theme::ICON_XS) / 2;
            Element::Badge(symbol).paint(canvas, assets, &style, x, symbol_y);
            let color = faded(words, opacity);
            let width = assets.text.measure(&line.time, theme::CAPTION).0;
            let left = (x + self.content_width).saturating_sub(width) * scale;
            let text = &mut assets.text;
            text.draw(
                canvas,
                &line.time,
                theme::CAPTION,
                scale,
                color,
                left,
                y * scale,
            );
        }
    }
}
