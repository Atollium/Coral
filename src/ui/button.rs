use std::time::{Duration, Instant};

use resvg::tiny_skia::PixmapMut;

use super::{
    border, faded, fill_rounded, glow,
    icon::Icon,
    layout::{Element, Style},
    motion::{self, Tween},
    ring,
    state::{mix, Fade, Input, Rect, Response, State},
    text::Text,
    theme::{self, Theme},
    toggle, Assets, Glow,
};

pub const HEIGHT: u32 = theme::CONTROL;
pub const TILE: u32 = theme::CONTROL_L;
const PADDING: u32 = theme::ROW_INSET;
const RADIUS: u32 = theme::RADIUS;
pub const SPACING: u32 = theme::SPACE_XS;
const MARK_HEIGHT: u32 = theme::STROKE_MARK;
const CURSOR_HEIGHT: u32 = 16;
const RUNNING_LENGTH: f32 = theme::STROKE_MARK as f32;
const FOCUSED_LENGTH: f32 = 16.0;
const GHOST: f32 = 0.35;
const GLOW_STRENGTH: f32 = 0.32;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Mark {
    #[default]
    None,
    Running,
    Focused,
}

#[derive(Clone, Copy)]
pub struct Drain {
    pub left: f32,
    pub held: f32,
}

pub struct Button {
    pub drain: Option<Drain>,
    pub bare: bool,
    pub state: State,
    mark: Mark,
    line: Tween,
    pub presence: f32,
    pub left: bool,
    pub inset: u32,
    pub trailing: Option<Icon>,
    pub cursor: Fade,
    pub danger: Fade,
    pub warns: bool,
    pub critical: bool,
    pub badge: Option<Icon>,
    pub badged: Fade,
    pub switch: Option<Fade>,
    pub ghost: Option<Icon>,
    shift: Tween,
    change: Option<(Option<Element>, Tween)>,
    area: Rect,
    pub content: Element,
}

impl Button {
    pub fn new(x: u32, y: u32, content: Element, text: &mut Text) -> Self {
        let width = (content.size(text).0 + 2 * PADDING).max(HEIGHT);
        Self::sized(
            Rect {
                x,
                y,
                width,
                height: HEIGHT,
            },
            content,
        )
    }

    pub fn sized(area: Rect, content: Element) -> Self {
        Self {
            drain: None,
            bare: false,
            state: State::default(),
            mark: Mark::None,
            line: Tween::new(0.0),
            presence: 1.0,
            left: false,
            inset: PADDING,
            trailing: None,
            cursor: Fade::default(),
            danger: Fade::default(),
            warns: false,
            critical: false,
            badge: None,
            badged: Fade::default(),
            switch: None,
            ghost: None,
            shift: Tween::new(0.0),
            change: None,
            area,
            content,
        }
    }

    pub fn tile(x: u32, y: u32, content: Element) -> Self {
        let area = Rect {
            x,
            y,
            width: TILE,
            height: TILE,
        };
        let mut button = Self::sized(area, content);
        button.state.subtle = true;
        button
    }

    pub fn area(&self) -> Rect {
        self.area
    }

    pub fn place(&mut self, area: Rect) {
        self.area = area;
    }

    pub fn set_y(&mut self, y: u32) {
        self.area.y = y;
    }

    pub fn set_x(&mut self, x: u32) {
        self.area.x = x;
    }

    pub fn shown_y(&self, now: Instant) -> f32 {
        self.area.y as f32 + self.shift.value(now)
    }

    pub fn glide_from(&mut self, y: f32, length: Duration, now: Instant) {
        self.shift = Tween::new(y - self.area.y as f32);
        self.shift.go(0.0, length, now);
    }

    pub fn scroll_out(&mut self, by: f32, now: Instant) {
        self.shift.go(self.shift.target() - by, motion::QUICK, now);
    }

    pub fn carry(&mut self, old: &Button, now: Instant) {
        self.state.carry(&old.state);
        for (new, old) in [
            (&mut self.cursor, old.cursor),
            (&mut self.danger, old.danger),
        ] {
            let on = *new == Fade::at(true);
            *new = old;
            new.set(on, now);
        }
        self.change = if self.content == old.content {
            old.change.clone()
        } else {
            Some((Some(old.content.clone()), Tween::appear(now)))
        };
    }

    pub fn arrive(&mut self, now: Instant) {
        self.change = Some((None, Tween::appear(now)));
    }

    pub fn set_width(&mut self, width: u32) {
        self.area.width = width;
    }

    pub fn set_mark(&mut self, mark: Mark, now: Instant) -> bool {
        let changed = self.mark != mark;
        self.mark = mark;
        let length = match mark {
            Mark::None => 0.0,
            Mark::Running => RUNNING_LENGTH,
            Mark::Focused => FOCUSED_LENGTH,
        };
        self.line.go(length, motion::QUICK, now);
        changed
    }

    pub fn handle(&mut self, input: Input) -> Response {
        self.state.handle(self.area, input)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.state.animating(now)
            || self.cursor.animating(now)
            || self.danger.animating(now)
            || self.badged.animating(now)
            || self.switch.is_some_and(|switch| switch.animating(now))
            || self.line.animating(now)
            || self.shift.animating(now)
            || self
                .change
                .as_ref()
                .is_some_and(|(_, at)| at.animating(now))
    }

    fn alarm(&self, now: Instant) -> f32 {
        let level = self.danger.level(now);
        if !self.warns {
            return level;
        }
        if self.state.focused {
            return 1.0;
        }
        let (hovered, pressed) = self.state.pointer_levels(now);
        level.max(hovered).max(pressed)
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
        let heading = matches!(
            &self.content,
            Element::Row(parts) if parts.iter().any(|part| matches!(part, Element::Title(_)))
        );
        let symbol = if heading {
            theme.accent_text
        } else if self.state.on_surface {
            let quiet = self.state.subtle || self.state.row || self.state.tinted;
            let lit = if quiet { theme.accent_text } else { color };
            mix(theme.muted, lit, self.state.active_level(now))
        } else {
            color
        };
        let (background, color, symbol) = if self.bare {
            let quiet = mix(theme.muted, theme.text, self.state.active_level(now));
            (None, quiet, quiet)
        } else {
            (background, color, symbol)
        };
        let alarm = self.alarm(now);
        let color = mix(color, theme.danger, alarm);
        let symbol = mix(symbol, theme.danger, alarm);
        let mut area = self.area;
        let shift = self.shift.value(now).round() as i32;
        area.y = area.y.saturating_add_signed(shift);
        let radius = if self.left {
            theme::RADIUS_ITEM
        } else {
            RADIUS
        };
        let primary = !(self.state.row || self.state.subtle || self.state.tinted || self.bare);
        let lit = self.state.active_level(now) * self.presence;
        if primary && !self.state.disabled && lit > 0.0 {
            let shadow = Glow {
                offset: 3.0,
                blur: 12.0,
                spread: 0.0,
                strength: GLOW_STRENGTH * lit,
            };
            glow(canvas, area, theme.glow, shadow, scale);
        }
        if let Some(background) = background {
            let background = faded(background, self.presence);
            fill_rounded(canvas, area, radius, background, scale);
            if primary && lit > 0.0 {
                let shine = mix(background, theme.highlight, 0.12 * lit);
                border(canvas, area, radius, shine, scale);
            }
        }
        let (width, height) = self.content.size(&mut assets.text);
        let style = Style {
            color,
            symbol,
            muted: theme.muted,
            line: theme.divider,
            danger: theme.danger,
            fill: self.state.active_level(now),
            scale,
            zoom: 0.5 + 0.5 * self.presence,
            opacity: self.presence,
        };
        let x = if self.left {
            area.x + self.inset
        } else {
            area.x + area.width.saturating_sub(width) / 2
        };
        let reserved = if self.drain.is_some() {
            theme::SPACE_XS
        } else {
            0
        };
        let y = area.y + area.height.saturating_sub(reserved + height) / 2;
        if let Some(name) = self.ghost {
            let under = background.unwrap_or(theme.bg);
            let style = Style {
                color: mix(under, color, GHOST),
                ..style
            };
            let leading = matches!(
                &self.content,
                Element::Row(parts) if matches!(parts.first(), Some(Element::Leading(_)))
            );
            let (under_icon, under_y) = if leading {
                (
                    Element::Leading(name),
                    y + height.saturating_sub(theme::ICON) / 2,
                )
            } else {
                (Element::Icon(name), y)
            };
            under_icon.paint(canvas, assets, &style, x, under_y);
        }
        let mut arrived = 1.0;
        match &self.change {
            Some((Some(old), at)) if at.animating(now) => {
                let (old_width, old_height) = old.size(&mut assets.text);
                let old_x = if self.left {
                    x
                } else {
                    area.x + area.width.saturating_sub(old_width) / 2
                };
                let old_y = area.y + area.height.saturating_sub(reserved + old_height) / 2;
                let (t, from) = (at.value(now), (old_x, old_y));
                self.content
                    .paint_change(old, canvas, assets, &style, t, from, (x, y));
            }
            change => {
                if let Some((None, at)) = change {
                    arrived = at.value(now);
                }
                let style = Style {
                    opacity: style.opacity * arrived,
                    ..style
                };
                self.content.paint(canvas, assets, &style, x, y);
            }
        }

        let badged = self.badged.level(now);
        if let Some(name) = self.badge.filter(|_| badged > 0.0) {
            let side = theme::ICON_XS + theme::SPACE_XXS;
            let corner = Rect {
                x: area.x + area.width.saturating_sub(side + theme::SPACE_XXS),
                y: area.y + area.height.saturating_sub(side + theme::SPACE_XXS),
                width: side,
                height: side,
            };
            let under = faded(background.unwrap_or(theme.bg), badged);
            fill_rounded(canvas, corner, side / 2, under, scale);
            let style = Style {
                color: theme.danger,
                symbol: theme.danger,
                muted: theme.muted,
                line: theme.divider,
                danger: theme.danger,
                fill: 1.0,
                scale,
                zoom: 1.0,
                opacity: badged * self.presence,
            };
            let (x, y) = (corner.x + 1, corner.y + 1);
            Element::Badge(name).paint(canvas, assets, &style, x, y);
        }

        if let Some(name) = self.trailing {
            let style = Style {
                color: theme.muted,
                symbol: theme.muted,
                muted: theme.muted,
                line: theme.divider,
                danger: theme.danger,
                fill: 1.0,
                scale,
                zoom: 1.0,
                opacity: self.presence * arrived,
            };
            let x = area.x + area.width.saturating_sub(theme::ICON_XS + PADDING);
            let y = area.y + area.height.saturating_sub(theme::ICON_XS) / 2;
            Element::Badge(name).paint(canvas, assets, &style, x, y);
        }
        if let Some(switch) = self.switch {
            let shown = (switch.level(now), self.state.disabled);
            toggle::paint(canvas, theme, area, shown, scale);
        }
        let pill = Rect {
            x: area.x,
            y: area.y + area.height.saturating_sub(CURSOR_HEIGHT) / 2,
            width: theme::STROKE_MARK,
            height: CURSOR_HEIGHT,
        };
        if self.critical {
            let color = faded(theme.danger, self.presence);
            fill_rounded(canvas, pill, theme::RADIUS_MARK, color, scale);
        }
        let cursor = self.cursor.level(now);
        if cursor > 0.0 {
            let under = background.unwrap_or(theme.surface);
            let color = mix(under, theme.accent_text, cursor);
            fill_rounded(canvas, pill, theme::RADIUS_MARK, color, scale);
        }

        if let Some(drain) = self.drain {
            let full = area.width.saturating_sub(2 * PADDING);
            let bar = Rect {
                x: area.x + PADDING,
                y: area.y + area.height.saturating_sub(MARK_HEIGHT),
                width: (full as f32 * drain.left).round() as u32,
                height: MARK_HEIGHT,
            };
            if bar.width > 2 * theme::RADIUS_MARK {
                let color = mix(theme.accent_text, theme.muted, drain.held);
                fill_rounded(canvas, bar, theme::RADIUS_MARK, color, scale);
            }
        }

        let length = self.line.value(now).round() as u32;
        if length > 0 {
            let color = mix(theme.muted, theme.accent_text, self.state.active_level(now));
            let line = Rect {
                x: area.x + area.width.saturating_sub(length) / 2,
                y: area.y + area.height - MARK_HEIGHT,
                width: length.max(MARK_HEIGHT),
                height: MARK_HEIGHT,
            };
            fill_rounded(
                canvas,
                line,
                theme::RADIUS_MARK,
                faded(color, self.presence),
                scale,
            );
        }
        if self.state.focused {
            let color = if self.state.active() {
                theme.text
            } else {
                theme.accent_text
            };
            ring(canvas, area, radius, color, scale);
        }
    }
}
