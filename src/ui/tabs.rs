use std::time::Instant;

use resvg::tiny_skia::{
    FillRule, Path, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Stroke, Transform,
};

use super::{
    button::{self, Button},
    divider, fill_rounded,
    icon::Icon,
    layout::{label, Element},
    paint, ring,
    state::{mix, Fade, Input, Rect},
    theme::{self, Theme},
    Assets,
};

pub struct Tabs {
    buttons: Vec<Button>,
    dividers: Vec<Rect>,
    connected: Option<Connected>,
}

const INSET: u32 = theme::RADIUS_PANEL;

struct Connected {
    strip: Rect,
    names: Vec<&'static str>,
    shown: Vec<Fade>,
}

impl Tabs {
    pub fn new(x: u32, y: u32, width: u32, groups: &[&[(Icon, &str)]]) -> Self {
        let mut buttons = Vec::new();
        let mut dividers = Vec::new();
        let mut top = y;
        for (i, group) in groups.iter().enumerate() {
            if i > 0 {
                top += theme::SPACE_XXS;
                dividers.push(Rect {
                    x,
                    y: top,
                    width,
                    height: theme::DIVIDER,
                });
                top += theme::DIVIDER + theme::SPACE_XS;
            }
            for &(name, text) in *group {
                let area = Rect {
                    x,
                    y: top,
                    width,
                    height: button::HEIGHT,
                };
                let content = Element::Row(vec![Element::SmallIcon(name), label(text)]);
                let mut tab = Button::sized(area, content);
                tab.left = true;
                tab.state.on_surface = true;
                tab.state.row = true;
                buttons.push(tab);
                top += button::HEIGHT + theme::SPACE_XXS;
            }
        }
        Self {
            buttons,
            dividers,
            connected: None,
        }
    }

    pub fn row(width: u32, names: &[&'static str]) -> Self {
        let each = (width - 2 * INSET) / names.len() as u32;
        let buttons = (0..names.len() as u32)
            .map(|i| {
                let area = Rect {
                    x: INSET + i * each,
                    y: theme::SPACE_XS,
                    width: each,
                    height: button::HEIGHT,
                };
                Button::sized(area, label(""))
            })
            .collect();
        Self {
            buttons,
            dividers: Vec::new(),
            connected: Some(Connected {
                strip: Rect {
                    x: 0,
                    y: 0,
                    width,
                    height: button::HEIGHT + 2 * theme::SPACE_XS,
                },
                names: names.to_vec(),
                shown: (0..names.len()).map(|i| Fade::at(i == 0)).collect(),
            }),
        }
    }

    pub fn move_to(&mut self, y: u32) {
        if let Some(connected) = &mut self.connected {
            connected.strip.y = y;
        }
        for tab in &mut self.buttons {
            tab.set_y(y + theme::SPACE_XS);
        }
    }

    pub fn focus(&mut self, index: Option<usize>) {
        for (i, tab) in self.buttons.iter_mut().enumerate() {
            tab.state.focused = index == Some(i);
        }
    }

    pub fn select(&mut self, selected: usize) {
        let now = Instant::now();
        if let Some(connected) = &mut self.connected {
            for (i, shown) in connected.shown.iter_mut().enumerate() {
                shown.set(i == selected, now);
            }
            return;
        }
        for (i, tab) in self.buttons.iter_mut().enumerate() {
            tab.state.set_active(i == selected);
            tab.cursor.set(i == selected, now);
        }
    }

    pub fn handle(&mut self, input: Input) -> (bool, Option<usize>) {
        let mut redraw = false;
        let mut chosen = None;
        for (i, tab) in self.buttons.iter_mut().enumerate() {
            let response = tab.handle(input);
            redraw |= response.redraw;
            if response.clicked {
                chosen = Some(i);
            }
        }
        (redraw, chosen)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.connected
            .as_ref()
            .is_some_and(|c| c.shown.iter().any(|shown| shown.animating(now)))
            || self.buttons.iter().any(|tab| tab.animating(now))
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        if let Some(connected) = &self.connected {
            self.paint_connected(connected, canvas, theme, assets, scale, now);
            return;
        }
        for line in &self.dividers {
            divider(
                canvas,
                line.x,
                line.y,
                line.width,
                false,
                theme.divider,
                scale,
            );
        }
        for tab in &self.buttons {
            tab.paint(canvas, theme, assets, scale, now);
        }
    }
    fn paint_connected(
        &self,
        connected: &Connected,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let strip = connected.strip;
        let radius = theme::RADIUS_PANEL;
        let bottom = strip.y + strip.height;
        fill_rounded(canvas, strip, radius, theme.bg, scale);
        let square = Rect {
            y: bottom - radius,
            height: radius,
            ..strip
        };
        fill_rounded(canvas, square, 0, theme.bg, scale);
        let line = bottom - theme::DIVIDER;
        divider(
            canvas,
            strip.x,
            line,
            strip.width,
            false,
            theme.border,
            scale,
        );

        for (tab, shown) in self.buttons.iter().zip(&connected.shown) {
            let level = shown.level(now);
            if level == 0.0 {
                continue;
            }
            let area = tab.area();
            let shape = Rect {
                height: area.height + theme::SPACE_XS,
                ..area
            };
            let Some(mut layer) = Pixmap::new(canvas.width(), canvas.height()) else {
                continue;
            };
            let target = &mut layer.as_mut();
            let same = Transform::identity();
            if let Some(path) = outline_of(shape, scale, true) {
                let fill = paint(theme.surface);
                target.fill_path(&path, &fill, FillRule::Winding, same, None);
            }
            if let Some(path) = outline_of(shape, scale, false) {
                let stroke = Stroke {
                    width: scale as f32,
                    ..Stroke::default()
                };
                target.stroke_path(&path, &paint(theme.border), &stroke, same, None);
            }
            let fade = PixmapPaint {
                opacity: level,
                ..PixmapPaint::default()
            };
            canvas.draw_pixmap(0, 0, layer.as_ref(), &fade, same, None);
        }

        let tabs = self.buttons.iter().zip(&connected.names);
        for ((tab, name), shown) in tabs.zip(&connected.shown) {
            let selected = shown.level(now);
            let (hovered, pressed) = tab.state.pointer_levels(now);
            let area = tab.area();
            if hovered.max(pressed) > 0.0 {
                let rest = mix(theme.bg, theme.surface, selected);
                let hover = mix(theme.hover, theme.selected_hover, selected);
                let press = mix(theme.pressed, theme.selected_pressed, selected);
                let color = mix(mix(rest, hover, hovered), press, pressed);
                let fill = Rect {
                    x: area.x + theme::SPACE_XXS,
                    y: area.y + theme::SPACE_XXS,
                    width: area.width.saturating_sub(2 * theme::SPACE_XXS),
                    height: area.height.saturating_sub(2 * theme::SPACE_XXS),
                };
                fill_rounded(canvas, fill, theme::RADIUS, color, scale);
            }
            let (width, height) = assets.text.measure(name, theme::BODY);
            let x = (area.x + area.width.saturating_sub(width) / 2) * scale;
            let y = (area.y + area.height.saturating_sub(height) / 2) * scale;
            let color = mix(theme.muted, theme.text, selected.max(hovered));
            assets
                .text
                .draw(canvas, name, theme::BODY, scale, color, x, y);
            if tab.state.focused {
                ring(canvas, area, theme::RADIUS, theme.accent_text, scale);
            }
        }
    }
}

fn outline_of(tab: Rect, scale: u32, closed: bool) -> Option<Path> {
    let s = scale as f32;
    let half = s / 2.0;
    let left = tab.x as f32 * s + half;
    let right = (tab.x + tab.width) as f32 * s - half;
    let top = tab.y as f32 * s + half;
    let base = (tab.y + tab.height) as f32 * s - half;
    let r = theme::RADIUS_PANEL as f32 * s;
    let c = r * (1.0 - 0.552_285);

    let mut path = PathBuilder::new();
    path.move_to(left - r, base);
    path.cubic_to(left - c, base, left, base - c, left, base - r);
    path.line_to(left, top + r);
    path.cubic_to(left, top + c, left + c, top, left + r, top);
    path.line_to(right - r, top);
    path.cubic_to(right - c, top, right, top + c, right, top + r);
    path.line_to(right, base - r);
    path.cubic_to(right, base - c, right + c, base, right + r, base);
    if closed {
        path.line_to(right + r, base + half);
        path.line_to(left - r, base + half);
        path.close();
    }
    path.finish()
}
