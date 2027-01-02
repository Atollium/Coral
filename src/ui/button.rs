use std::time::{Duration, Instant};

use resvg::tiny_skia::PixmapMut;

use super::{
    border, faded, fill_rounded,
    icon::Icon,
    layout::{Element, Style},
    motion::{self, Tween},
    ring,
    state::{mix, Fade, Input, Rect, Response, State},
    text::Text,
    theme::{self, Theme},
    toggle, Assets,
};

pub const HEIGHT: u32 = theme::CONTROL;
pub const TILE: u32 = theme::CONTROL_L;
const PADDING: u32 = theme::ROW_INSET;
pub const SPACING: u32 = theme::SPACE_XS;
const MARK_HEIGHT: u32 = theme::STROKE_MARK;
const MARK_GAP: u32 = theme::SPACE_XXS;
const PILL_HEIGHT: u32 = 16;
const RUNNING_LENGTH: f32 = theme::STROKE_MARK as f32;
const FOCUSED_LENGTH: f32 = 16.0;
const GHOST: f32 = 0.35;
const HOVER_GROWTH: f32 = 0.1;
const PRESS_SHRINK: f32 = 0.22;
const LOADING_TRACK: u32 = 16;
const LOADING_SEGMENT: u32 = 6;
const LOADING_SWEEP: Duration = Duration::from_millis(1200);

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
    pub outlined: bool,
    /// Names a button that keeps its state when a list is reordered.
    pub key: Option<u8>,
    /// Draws the icon in the color a label would have.
    pub inked: bool,
    pub state: State,
    pub mark_above: bool,
    mark: Mark,
    line: Tween,
    stacked: bool,
    stack: Tween,
    pub presence: f32,
    pub left: bool,
    pub inset: u32,
    pub trailing: Option<Icon>,
    pub danger: Fade,
    pub concealed: Fade,
    pub editing: bool,
    pub warns: bool,
    pub critical: bool,
    pub badge: Option<Icon>,
    pub badged: Fade,
    pub switch: Option<Fade>,
    pub ghost: Option<Icon>,
    shift: Tween,
    dimming: Option<Fade>,
    change: Option<(Option<Element>, Tween)>,
    zoom: Tween,
    loading: Option<Instant>,
    area: Rect,
    pub content: Element,
}

fn changing(length: Duration, now: Instant) -> Tween {
    let mut tween = Tween::new(0.0);
    tween.go(1.0, length, now);
    tween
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
            outlined: false,
            key: None,
            inked: false,
            state: State::default(),
            mark_above: false,
            mark: Mark::None,
            line: Tween::new(0.0),
            stacked: false,
            stack: Tween::new(0.0),
            presence: 1.0,
            left: false,
            inset: PADDING,
            trailing: None,
            danger: Fade::default(),
            concealed: Fade::default(),
            editing: false,
            warns: false,
            critical: false,
            badge: None,
            badged: Fade::default(),
            switch: None,
            ghost: None,
            shift: Tween::new(0.0),
            dimming: None,
            change: None,
            zoom: Tween::new(1.0),
            loading: None,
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

    pub fn tray(x: u32, content: Element) -> Self {
        let area = Rect {
            x,
            y: (theme::BAR_HEIGHT - theme::CONTROL) / 2,
            width: theme::CONTROL,
            height: theme::CONTROL,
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
        self.zoom = old.zoom;
        let mut dimming = old.dimming.unwrap_or(Fade::at(old.state.disabled));
        dimming.set(self.state.disabled, now);
        self.dimming = Some(dimming);
        let alarmed = self.danger == Fade::at(true);
        self.danger = old.danger;
        self.danger.set(alarmed, now);
        let hidden = self.concealed == Fade::at(true);
        self.concealed = old.concealed;
        self.concealed.set(hidden, now);
        self.change = if self.content == old.content {
            old.change.clone()
        } else {
            Some((Some(old.content.clone()), changing(motion::SLOW, now)))
        };
    }

    pub fn swap(&mut self, content: Element, now: Instant) {
        if self.content != content {
            let old = std::mem::replace(&mut self.content, content);
            self.change = Some((Some(old), changing(motion::SLOW, now)));
        }
    }

    pub fn arrive(&mut self, now: Instant) {
        self.change = Some((None, Tween::appear(now)));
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

    fn indicator_y(&self, area: Rect) -> u32 {
        if self.mark_above {
            area.y
        } else {
            area.y + area.height - MARK_HEIGHT
        }
    }

    pub fn set_stacked(&mut self, stacked: bool, now: Instant) -> bool {
        let changed = self.stacked != stacked;
        self.stacked = stacked;
        let shown = if stacked { 1.0 } else { 0.0 };
        self.stack.go(shown, motion::QUICK, now);
        changed
    }

    pub fn handle(&mut self, input: Input) -> Response {
        let response = self.state.handle(self.area, input);
        self.resize_icon(Instant::now());
        response
    }

    fn resize_icon(&mut self, now: Instant) {
        let still = self.state.disabled || motion::reduced();
        let hovered = !still && self.state.hovered();
        let pressed = !still && self.state.pressed();
        let grown = if hovered { HOVER_GROWTH } else { 0.0 };
        let shrunk = if pressed { PRESS_SHRINK } else { 0.0 };
        self.zoom.go(1.0 + grown - shrunk, motion::QUICK, now);
    }

    pub fn set_loading(&mut self, loading: bool, now: Instant) -> bool {
        if loading == self.loading.is_some() {
            return false;
        }
        self.loading = loading.then_some(now);
        true
    }

    fn icon_zoom(&self, now: Instant) -> f32 {
        let has_icon = match &self.content {
            Element::Icon(_) | Element::SmallIcon(_) | Element::Image(..) => true,
            Element::Row(parts) => matches!(parts.first(), Some(Element::SmallIcon(_))),
            _ => false,
        };
        if has_icon {
            self.zoom.value(now)
        } else {
            1.0
        }
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.state.animating(now)
            || self.danger.animating(now)
            || self.concealed.animating(now)
            || self.dimming.is_some_and(|dimming| dimming.animating(now))
            || self.content.counting()
            || (self.content.animates() && !motion::reduced())
            || self.badged.animating(now)
            || self.switch.is_some_and(|switch| switch.animating(now))
            || self.line.animating(now)
            || self.stack.animating(now)
            || self.shift.animating(now)
            || self.zoom.animating(now)
            || (self.loading.is_some() && !motion::reduced())
            || self
                .change
                .as_ref()
                .is_some_and(|(_, at)| at.animating(now))
    }

    fn paint_segment(&self, canvas: &mut PixmapMut, theme: &Theme, scale: u32, now: Instant) {
        let (hovered, pressed) = self.state.pointer_levels(now);
        let chosen = self.state.active_level(now);
        if hovered.max(pressed).max(chosen) == 0.0 {
            return;
        }
        let wash = mix(mix(theme.bg, theme.hover, hovered), theme.pressed, pressed);
        let fill = mix(wash, theme.thumb, chosen);
        fill_rounded(canvas, self.area, theme::RADIUS, fill, scale);
        if chosen > 0.0 {
            let edge = mix(fill, theme.border, chosen);
            border(canvas, self.area, theme::RADIUS, edge, scale);
        }
    }

    fn paint_mark(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        area: Rect,
        scale: u32,
        now: Instant,
    ) {
        let length = self.line.value(now).round() as u32;
        if length == 0 {
            return;
        }
        let length = length.max(MARK_HEIGHT);
        let stack = self.stack.value(now).clamp(0.0, 1.0);
        let added = ((MARK_GAP + MARK_HEIGHT) as f32 * stack).round() as u32;
        let color = mix(theme.muted, theme.accent, self.state.active_level(now));
        let line = Rect {
            x: area.x + area.width.saturating_sub(length + added) / 2,
            y: self.indicator_y(area),
            width: length,
            height: MARK_HEIGHT,
        };
        let fill = faded(color, self.presence);
        fill_rounded(canvas, line, theme::RADIUS_MARK, fill, scale);
        if stack > 0.0 {
            let dot = Rect {
                x: line.x + length + MARK_GAP,
                width: MARK_HEIGHT,
                ..line
            };
            let fill = faded(color, self.presence * stack);
            fill_rounded(canvas, dot, theme::RADIUS_MARK, fill, scale);
        }
    }

    fn paint_loading(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        area: Rect,
        since: Instant,
        scale: u32,
        now: Instant,
    ) {
        let track = Rect {
            x: area.x + area.width.saturating_sub(LOADING_TRACK) / 2,
            y: self.indicator_y(area),
            width: LOADING_TRACK,
            height: MARK_HEIGHT,
        };
        let back = faded(theme.border, self.presence);
        fill_rounded(canvas, track, theme::RADIUS_MARK, back, scale);
        let sweeps =
            now.saturating_duration_since(since).as_secs_f32() / LOADING_SWEEP.as_secs_f32();
        let there_and_back = 1.0 - (2.0 * sweeps.fract() - 1.0).abs();
        let travel = (LOADING_TRACK - LOADING_SEGMENT) as f32;
        let segment = if motion::reduced() {
            track
        } else {
            let offset = travel * motion::STATE.ease(there_and_back);
            Rect {
                x: track.x + offset.round() as u32,
                width: LOADING_SEGMENT,
                ..track
            }
        };
        let fill = faded(theme.accent, self.presence);
        fill_rounded(canvas, segment, theme::RADIUS_MARK, fill, scale);
    }

    fn alarm(&self, now: Instant) -> f32 {
        if self.warns && !self.state.disabled {
            return 1.0;
        }
        self.danger.level(now)
    }

    fn dimmed(&self, color: u32, theme: &Theme, now: Instant) -> u32 {
        if self.state.readable {
            return color;
        }
        let Some(dimming) = self.dimming else {
            return color;
        };
        let lit = if self.state.disabled {
            theme.text
        } else {
            color
        };
        mix(lit, theme.faint, dimming.level(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        if self.bare {
            self.paint_segment(canvas, theme, scale, now);
        }
        let (background, color) = self.state.colors(theme, now);
        let color = self.dimmed(color, theme, now);
        let greyed = self.state.disabled && !self.state.readable;
        let symbol = if self.state.on_surface && !self.inked && !greyed {
            let lit = if self.state.marked {
                theme.accent
            } else {
                color
            };
            mix(theme.muted, lit, self.state.active_level(now))
        } else {
            color
        };
        let (background, color, symbol) = if self.bare {
            let (hovered, _) = self.state.pointer_levels(now);
            let lit = self.state.active_level(now).max(hovered);
            let quiet = mix(theme.muted, theme.text, lit);
            (None, quiet, quiet)
        } else {
            (background, color, symbol)
        };
        let alarm = self.alarm(now);
        let opacity = self.presence * (1.0 - self.concealed.level(now));
        let color = mix(color, theme.danger, alarm);
        let symbol = mix(symbol, theme.danger, alarm);
        let mut area = self.area;
        let shift = self.shift.value(now).round() as i32;
        area.y = area.y.saturating_add_signed(shift);
        if let Some(background) = background {
            let background = faded(background, opacity);
            fill_rounded(canvas, area, theme::RADIUS, background, scale);
        }
        if self.outlined {
            let edge = faded(theme.border, self.presence);
            border(canvas, area, theme::RADIUS, edge, scale);
        }
        let (width, height) = self.content.size(&mut assets.text);
        let style = Style {
            color,
            symbol,
            muted: theme.muted,
            line: theme.divider,
            shade: theme.hover,
            danger: theme.danger,
            fill: self.state.active_level(now),
            scale,
            zoom: (0.5 + 0.5 * self.presence) * self.icon_zoom(now),
            opacity,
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
            let dim = mix(under, color, GHOST);
            let style = Style {
                color: dim,
                symbol: dim,
                ..style
            };
            let leading = matches!(
                &self.content,
                Element::Row(parts) if matches!(parts.first(), Some(Element::Leading(_)))
            );
            let (under_icon, under_y) = if leading {
                (
                    Element::Leading(name),
                    y + height.saturating_sub(theme::ICON_S) / 2,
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
                shade: theme.hover,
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
            let tone = if name == Icon::Check {
                theme.accent
            } else {
                theme.muted
            };
            let style = Style {
                color: tone,
                symbol: tone,
                muted: theme.muted,
                line: theme.divider,
                shade: theme.hover,
                danger: theme.danger,
                fill: 1.0,
                scale,
                zoom: 1.0,
                opacity: self.presence * arrived,
            };
            let side = name.badge_side();
            let x = area.x + area.width.saturating_sub(side + PADDING);
            let y = area.y + area.height.saturating_sub(side) / 2;
            Element::Badge(name).paint(canvas, assets, &style, x, y);
        }
        if let Some(switch) = self.switch {
            let shown = (switch.level(now), self.state.disabled);
            toggle::paint(canvas, theme, area, shown, scale);
        }
        if self.critical {
            let pill = Rect {
                x: area.x,
                y: area.y + area.height.saturating_sub(PILL_HEIGHT) / 2,
                width: theme::STROKE_MARK,
                height: PILL_HEIGHT,
            };
            let color = faded(theme.danger, self.presence);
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
                let color = mix(theme.outline, theme.border, drain.held);
                fill_rounded(canvas, bar, theme::RADIUS_MARK, color, scale);
            }
        }

        match self.loading {
            Some(since) => self.paint_loading(canvas, theme, area, since, scale, now),
            None => self.paint_mark(canvas, theme, area, scale, now),
        }
        if self.editing {
            border(canvas, area, theme::RADIUS, theme.accent, scale);
        }
        if self.state.focused {
            let color = if self.state.active() && !self.state.subtle {
                theme.text
            } else {
                theme.accent
            };
            ring(canvas, area, theme::RADIUS, color, scale);
        }
    }
}
