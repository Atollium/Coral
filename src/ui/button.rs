//! A button around any element.

use std::time::{Duration, Instant};

use resvg::tiny_skia::PixmapMut;

use super::{
    faded, fill_rounded,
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
/// Side of a square icon button, as on the taskbar.
pub const TILE: u32 = theme::CONTROL_L;
const PADDING: u32 = theme::ROW_INSET;
const RADIUS: u32 = theme::RADIUS;
/// Space between neighboring buttons.
pub const SPACING: u32 = theme::SPACE_XS;
const MARK_HEIGHT: u32 = theme::STROKE_MARK;
const CURSOR_HEIGHT: u32 = 16;
const GHOST: f32 = 0.35;

/// The line along the bottom of a button.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Mark {
    #[default]
    None,
    /// Short and gray.
    Running,
    /// Longer, in the accent color.
    Focused,
}

pub struct Button {
    pub state: State,
    mark: Mark,
    /// Length of the line under the button.
    line: Tween,
    /// Icon size, which shrinks while a tile is held.
    zoom: Tween,
    /// 0 to 1 while an app's button appears or leaves.
    pub presence: f32,
    /// Content starts at the left edge, as in a menu.
    pub left: bool,
    pub inset: u32,
    pub trailing: Option<Icon>,
    /// The line at the left of a selected tab, or a row chosen with the keyboard.
    pub cursor: Fade,
    /// Fades the content to the danger color, as for something muted.
    pub danger: Fade,
    /// A small danger-colored icon in the bottom right corner, and whether it
    /// shows.
    pub badge: Option<Icon>,
    pub badged: Fade,
    pub switch: Option<Fade>,
    /// A dim icon under the content, such as the full signal behind a weak one.
    pub ghost: Option<Icon>,
    /// How far from its place it is drawn while gliding there.
    shift: Tween,
    /// The content being changed from, none for a button that is new, and how
    /// far the change is.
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
            state: State::default(),
            mark: Mark::None,
            line: Tween::new(0.0),
            zoom: Tween::new(1.0),
            presence: 1.0,
            left: false,
            inset: PADDING,
            trailing: None,
            cursor: Fade::default(),
            danger: Fade::default(),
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

    /// A square button with a quiet active look.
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

    /// Where it is drawn now.
    pub fn shown_y(&self, now: Instant) -> f32 {
        self.area.y as f32 + self.shift.value(now)
    }

    /// Glides into its place from where it was drawn before.
    pub fn glide_from(&mut self, y: f32, length: Duration, now: Instant) {
        self.shift = Tween::new(y - self.area.y as f32);
        self.shift.go(0.0, length, now);
    }

    /// Glides `by` further up, out of a list that scrolled.
    pub fn scroll_out(&mut self, by: f32, now: Instant) {
        self.shift
            .go(self.shift.target() - by, motion::QUICK, now);
    }

    /// Takes over from the button this one replaces, so nothing restarts or
    /// snaps.
    pub fn carry(&mut self, old: &Button, now: Instant) {
        self.state.carry(&old.state);
        self.zoom = old.zoom;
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

    /// Fades in the content of a button that was not there before.
    pub fn arrive(&mut self, now: Instant) {
        self.change = Some((None, Tween::appear(now)));
    }

    /// Stretches the button, keeping its content centered.
    pub fn set_width(&mut self, width: u32) {
        self.area.width = width;
    }

    /// Returns whether the mark changed.
    pub fn set_mark(&mut self, mark: Mark, now: Instant) -> bool {
        let changed = self.mark != mark;
        self.mark = mark;
        let length = match mark {
            Mark::None => 0.0,
            Mark::Running => 6.0,
            Mark::Focused => 16.0,
        };
        self.line.go(length, motion::QUICK, now);
        changed
    }

    pub fn handle(&mut self, input: Input) -> Response {
        let response = self.state.handle(self.area, input);
        if self.state.subtle {
            let now = Instant::now();
            if self.state.pressed() {
                self.zoom.go(0.82, motion::QUICK, now);
            } else {
                self.zoom.spring(1.0, motion::SLOW, now);
            }
        }
        response
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.state.animating(now)
            || self.cursor.animating(now)
            || self.danger.animating(now)
            || self.badged.animating(now)
            || self.switch.is_some_and(|switch| switch.animating(now))
            || self.line.animating(now)
            || self.zoom.animating(now)
            || self.shift.animating(now)
            || self
                .change
                .as_ref()
                .is_some_and(|(_, at)| at.animating(now))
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
        let color = mix(color, theme.danger, self.danger.level(now));
        let mut area = self.area;
        let shift = self.shift.value(now).round() as i32;
        area.y = area.y.saturating_add_signed(shift);
        if let Some(background) = background {
            let background = faded(background, self.presence);
            fill_rounded(canvas, area, RADIUS, background, scale);
        }
        let (width, height) = self.content.size(&mut assets.text);
        let style = Style {
            color,
            muted: theme.muted,
            line: theme.divider,
            fill: self.state.active_level(now),
            scale,
            zoom: self.zoom.value(now) * (0.5 + 0.5 * self.presence),
            opacity: self.presence,
        };
        let x = if self.left {
            area.x + self.inset
        } else {
            area.x + area.width.saturating_sub(width) / 2
        };
        let y = area.y + area.height.saturating_sub(height) / 2;
        if let Some(name) = self.ghost {
            // Dimmed from the content's own color, so it follows its changes.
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
                let old_y = area.y + area.height.saturating_sub(old_height) / 2;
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
            // Cut out of the content, so the two do not run together.
            let under = faded(background.unwrap_or(theme.bg), badged);
            fill_rounded(canvas, corner, side / 2, under, scale);
            let style = Style {
                color: theme.danger,
                muted: theme.muted,
                line: theme.divider,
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
                muted: theme.muted,
                line: theme.divider,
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
            toggle::paint(canvas, theme, area, switch.level(now), scale);
        }
        let cursor = self.cursor.level(now);
        if cursor > 0.0 {
            let pill = Rect {
                x: area.x,
                y: area.y + area.height.saturating_sub(CURSOR_HEIGHT) / 2,
                width: theme::STROKE_MARK,
                height: CURSOR_HEIGHT,
            };
            // It fades in from the color under it.
            let under = background.unwrap_or(theme.surface);
            let color = mix(under, theme.accent_text, cursor);
            fill_rounded(canvas, pill, theme::RADIUS_MARK, color, scale);
        }

        let length = self.line.value(now).round() as u32;
        if length > 0 {
            let color = mix(theme.muted, theme.accent_text, self.state.active_level(now));
            // Inside the bottom edge, over the background.
            let line = Rect {
                x: area.x + area.width.saturating_sub(length) / 2,
                y: area.y + area.height - MARK_HEIGHT,
                width: length.max(2),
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
            // An accent ring would vanish on an accent fill.
            let color = if self.state.active() {
                theme.text
            } else {
                theme.accent_text
            };
            ring(canvas, area, RADIUS, color, scale);
        }
    }
}
