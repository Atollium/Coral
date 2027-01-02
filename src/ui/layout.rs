use std::{path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapMut, PixmapPaint, PixmapRef, Transform};

use super::{
    boot_clock::since_boot,
    graph,
    icon::Icon,
    motion, spinner,
    state::{mix, Rect},
    text::{rises, Text},
    theme, Assets,
};

pub const ELAPSED_LIMIT: Duration = Duration::from_millis(100 * 60 * 60 * 1000 - 10);
const GAP: u32 = theme::SPACE_XS;
const ICON_GAP: u32 = theme::SPACE_S;
const LINE_GAP: u32 = 0;
const LIVE_SPINNER_DROP: u32 = theme::SPACE_XXS;
pub const THUMBNAIL: (u32, u32) = (200, 120);
const PREVIEW: (u32, u32) = (theme::CONTROL_L, theme::CONTROL_S);

#[derive(Clone, PartialEq)]
pub enum Element {
    Icon(Icon),
    Leading(Icon),
    SmallIcon(Icon),
    Badge(Icon),
    Label(String),
    Title(String),
    Caption(String),
    Quiet(String),
    Detail(String),
    Display(String),
    Alert(String, theme::Type),
    Stack(Vec<Element>),
    Pair(String, String, u32),
    Image(Option<PathBuf>, u32),
    Thumbnail(Option<Rc<Pixmap>>),
    Preview(Arc<Pixmap>),
    Rule,
    Spinner,
    Rolling(String),
    Counter(String, u64),
    RollingDisplay(String),
    Elapsed(Duration, Option<Duration>),
    Live(String, Option<String>, u32),
    Graph(String, graph::Trace, u32),
    Row(Vec<Element>),
    Spread(Box<Element>, Box<Element>, u32),
    Column(Vec<Element>),
}

pub fn parted(text: &str) -> Element {
    lines(text, |part| {
        if part.ends_with('%') {
            Element::Rolling(part.into())
        } else {
            label(part)
        }
    })
}

pub fn parted_caption(text: &str) -> Element {
    lines(text, |part| Element::Caption(part.into()))
}

pub fn parted_quiet(text: &str) -> Element {
    lines(text, |part| Element::Quiet(part.into()))
}

pub fn parted_alert(text: &str) -> Element {
    lines(text, |part| Element::Alert(part.into(), theme::CAPTION))
}

fn lines(text: &str, line: fn(&str) -> Element) -> Element {
    let mut parts = Vec::new();
    for (i, part) in text.split('\n').enumerate() {
        if i > 0 {
            parts.push(Element::Rule);
        }
        parts.push(line(part));
    }
    Element::Row(parts)
}

fn hundredths(banked: Duration, since: Option<Duration>) -> String {
    let current = since.map(|since| since_boot().saturating_sub(since));
    let elapsed = (banked + current.unwrap_or_default()).min(ELAPSED_LIMIT);
    format!("{:02}", elapsed.subsec_millis() / 10)
}

pub fn icon(name: Icon) -> Element {
    Element::Icon(name)
}

pub fn label(text: &str) -> Element {
    Element::Label(text.into())
}

pub fn image(path: Option<PathBuf>) -> Element {
    Element::Image(path, theme::ICON_APP)
}

fn words(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().filter(|c| !c.is_ascii_digit())
}

#[derive(Clone, Copy)]
pub struct Style {
    pub color: u32,
    pub symbol: u32,
    pub muted: u32,
    pub line: u32,
    pub shade: u32,
    pub danger: u32,
    pub fill: f32,
    pub scale: u32,
    pub zoom: f32,
    pub opacity: f32,
}

fn stamp(canvas: &mut PixmapMut, image: PixmapRef, x: u32, y: u32, zoom: f32, opacity: f32) {
    let (w, h) = (image.width() as f32, image.height() as f32);
    let (cx, cy) = (x as f32 + w / 2.0, y as f32 + h / 2.0);
    let paint = PixmapPaint {
        opacity: opacity.clamp(0.0, 1.0),
        quality: if zoom == 1.0 {
            FilterQuality::Nearest
        } else {
            FilterQuality::Bilinear
        },
        ..PixmapPaint::default()
    };
    let transform = Transform::from_row(zoom, 0.0, 0.0, zoom, cx * (1.0 - zoom), cy * (1.0 - zoom));
    canvas.draw_pixmap(x as i32, y as i32, image, &paint, transform, None);
}

fn preview_frame(image: &Pixmap, x: u32, y: u32) -> Rect {
    let (box_width, box_height) = PREVIEW;
    let fit = (box_width as f32 / image.width() as f32)
        .min(box_height as f32 / image.height() as f32)
        .min(1.0);
    let fitted = |side: u32| ((side as f32 * fit).round() as u32).max(1);
    let (width, height) = (fitted(image.width()), fitted(image.height()));
    Rect {
        x: x + box_width.saturating_sub(width) / 2,
        y: y + box_height.saturating_sub(height) / 2,
        width,
        height,
    }
}

fn thumbnail_frame(image: Option<&Pixmap>, x: u32, y: u32) -> Rect {
    let (box_width, box_height) = THUMBNAIL;
    let (width, height) = image.map_or(THUMBNAIL, |image| {
        let fit = (box_width as f32 / image.width() as f32)
            .min(box_height as f32 / image.height() as f32);
        let fitted = |side: u32| (side as f32 * fit).round() as u32;
        (fitted(image.width()), fitted(image.height()))
    });
    Rect {
        x: x + (box_width - width) / 2,
        y: y + (box_height - height) / 2,
        width,
        height,
    }
}

fn paint_thumbnail(canvas: &mut PixmapMut, image: Option<&Pixmap>, style: &Style, x: u32, y: u32) {
    let frame = thumbnail_frame(image, x, y);
    if let Some(image) = image {
        paint_fitted(canvas, image, frame, style);
    }
    paint_outline(canvas, frame, style);
}

fn paint_fitted(canvas: &mut PixmapMut, image: &Pixmap, frame: Rect, style: &Style) {
    let scale = style.scale;
    let across = (frame.width * scale) as f32 / image.width() as f32;
    let down = (frame.height * scale) as f32 / image.height() as f32;
    let (left, top) = ((frame.x * scale) as f32, (frame.y * scale) as f32);
    let transform = Transform::from_row(across, 0.0, 0.0, down, left, top);
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        opacity: style.opacity,
        ..PixmapPaint::default()
    };
    canvas.draw_pixmap(0, 0, image.as_ref(), &paint, transform, None);
}

fn paint_outline(canvas: &mut PixmapMut, frame: Rect, style: &Style) {
    let color = super::faded(style.line, style.opacity);
    super::border(canvas, frame, 0, color, style.scale);
}

fn paint_graph(
    canvas: &mut PixmapMut,
    trace: &graph::Trace,
    ceiling: f32,
    area: Rect,
    style: &Style,
) {
    let line = super::faded(style.color, style.opacity);
    let shade = super::faded(style.shade, style.opacity);
    graph::paint(canvas, trace, ceiling, area, line, shade, style.scale);
}

impl Element {
    pub fn size(&self, text: &mut Text) -> (u32, u32) {
        match self {
            Element::Icon(_) => (theme::ICON, theme::ICON),
            Element::Leading(_) => (theme::ICON_S, theme::ICON_S),
            Element::SmallIcon(_) => (theme::ICON_S, theme::ICON_S),
            Element::Badge(name) => (name.badge_side(), name.badge_side()),
            Element::Image(_, size) => (*size, *size),
            Element::Caption(caption) => text.measure(caption, theme::CAPTION_MUTED),
            Element::Quiet(words) => text.measure(words, theme::BODY_MUTED),
            Element::Detail(detail) => text.measure(detail, theme::CAPTION),
            Element::Display(display) => text.measure(display, theme::DISPLAY),
            Element::Alert(alert, size) => text.measure(alert, *size),
            Element::Pair(key, _, width) => (*width, text.measure(key, theme::CAPTION_MUTED).1),
            Element::Stack(children) => {
                children
                    .iter()
                    .enumerate()
                    .fold((0, 0), |(width, height), (i, child)| {
                        let (w, h) = child.size(text);
                        let gap = if i == 0 { 0 } else { LINE_GAP };
                        (width.max(w), height + gap + h)
                    })
            }
            Element::Thumbnail(_) => THUMBNAIL,
            Element::Preview(_) => PREVIEW,
            Element::Rule => (theme::DIVIDER, theme::ICON_XS),
            Element::Spinner => (spinner::SIDE, spinner::SIDE),
            Element::Rolling(value) | Element::Counter(value, _) => {
                text.measure(value, theme::BODY)
            }
            Element::RollingDisplay(value) => text.measure(value, theme::DISPLAY),
            Element::Elapsed(..) => text.measure("00", theme::BODY),
            Element::Live(key, _, width) => (*width, text.measure(key, theme::CAPTION_MUTED).1),
            Element::Graph(_, _, width) => (*width, graph::HEIGHT),
            Element::Label(label) => text.measure(label, theme::BODY),
            Element::Title(title) => text.measure(title, theme::TITLE),
            Element::Spread(left, right, width) => {
                (*width, left.size(text).1.max(right.size(text).1))
            }
            Element::Row(children) => {
                children
                    .iter()
                    .enumerate()
                    .fold((0, 0), |(width, height), (i, child)| {
                        let (w, h) = child.size(text);
                        let gap = if i == 0 { 0 } else { ICON_GAP };
                        (width + gap + w, height.max(h))
                    })
            }
            Element::Column(children) => {
                children
                    .iter()
                    .enumerate()
                    .fold((0, 0), |(width, height), (i, child)| {
                        let (w, h) = child.size(text);
                        let gap = if i == 0 { 0 } else { GAP };
                        (width.max(w), height + gap + h)
                    })
            }
        }
    }

    fn places(&self, text: &mut Text, x: u32, y: u32) -> Vec<(u32, u32)> {
        let height = self.size(text).1;
        let (mut left, mut top) = (x, y);
        match self {
            Element::Row(children) => children
                .iter()
                .map(|child| {
                    let (w, h) = child.size(text);
                    let at = (left, y + (height - h) / 2);
                    left += w + ICON_GAP;
                    at
                })
                .collect(),
            Element::Spread(left, right, width) => {
                let (left_height, (right_width, right_height)) =
                    (left.size(text).1, right.size(text));
                vec![
                    (x, y + (height - left_height) / 2),
                    (
                        x + width.saturating_sub(right_width),
                        y + (height - right_height) / 2,
                    ),
                ]
            }
            Element::Stack(children) => children
                .iter()
                .map(|child| {
                    let at = (x, top);
                    top += child.size(text).1 + LINE_GAP;
                    at
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn change_length(&self) -> Duration {
        if self.rolls() {
            motion::ROLL
        } else {
            motion::SLOW
        }
    }

    fn rolls(&self) -> bool {
        match self {
            Element::Rolling(_)
            | Element::Counter(..)
            | Element::RollingDisplay(_)
            | Element::Live(..) => true,
            Element::Spread(left, right, _) => left.rolls() || right.rolls(),
            Element::Row(children) | Element::Stack(children) | Element::Column(children) => {
                children.iter().any(Element::rolls)
            }
            _ => false,
        }
    }

    pub fn counting(&self) -> bool {
        matches!(self, Element::Elapsed(_, Some(_)))
    }

    pub fn animates(&self) -> bool {
        match self {
            Element::Graph(_, trace, _) => trace.scrolling(),
            Element::Spinner | Element::Live(_, None, _) => true,
            Element::Spread(left, right, _) => left.animates() || right.animates(),
            Element::Row(children) | Element::Stack(children) | Element::Column(children) => {
                children.iter().any(Element::animates)
            }
            _ => false,
        }
    }

    pub fn updates(&self, old: &Element) -> bool {
        matches!(
            (self, old),
            (Element::Live(key, ..), Element::Live(before, ..))
                | (Element::Graph(key, ..), Element::Graph(before, ..))
                if key == before
        )
    }

    fn paint_live_value(
        &self,
        canvas: &mut PixmapMut,
        assets: &mut Assets,
        style: &Style,
        x: u32,
        y: u32,
    ) {
        let Element::Live(_, value, width) = self else {
            return;
        };
        let scale = style.scale;
        let end = x + width;
        let Some(value) = value else {
            if style.opacity > 0.0 {
                let color = super::faded(style.muted, style.opacity);
                let left = end.saturating_sub(spinner::SIDE);
                spinner::paint(canvas, left, y + LIVE_SPINNER_DROP, color, scale);
            }
            return;
        };
        let taken = assets.text.measure(value, theme::CAPTION).0.min(*width);
        let color = super::faded(style.color, style.opacity);
        let (left, top) = ((end - taken) * scale, y * scale);
        assets
            .text
            .draw(canvas, value, theme::CAPTION, scale, color, left, top);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_change(
        &self,
        old: &Element,
        canvas: &mut PixmapMut,
        assets: &mut Assets,
        style: &Style,
        t: f32,
        from: (u32, u32),
        to: (u32, u32),
    ) {
        let faded = |opacity: f32| Style {
            opacity: style.opacity * opacity,
            ..*style
        };
        let between = |a: u32, b: u32| (a as f32 + (b as f32 - a as f32) * t).round() as u32;
        let (x, y) = (between(from.0, to.0), between(from.1, to.1));
        match (old, self) {
            (Element::Elapsed(..), Element::Elapsed(..)) => {
                self.paint(canvas, assets, style, x, y);
            }
            (Element::RollingDisplay(a), Element::RollingDisplay(b)) if a != b => {
                let color = super::faded(style.color, style.opacity);
                let scale = style.scale;
                let before = (a.as_str(), (from.0 * scale, y * scale));
                let after = (b.as_str(), (to.0 * scale, y * scale));
                let size = theme::DISPLAY;
                assets
                    .text
                    .draw_change(canvas, before, after, size, scale, color, t, rises(a, b));
            }
            (Element::Graph(_, before, _), Element::Graph(_, after, width)) => {
                let (from, to) = (before.ceiling as f32, after.ceiling as f32);
                let area = Rect {
                    x,
                    y,
                    width: *width,
                    height: graph::HEIGHT,
                };
                paint_graph(canvas, after, from + (to - from) * t, area, style);
            }
            (Element::Rolling(a), Element::Rolling(b)) if a != b => {
                let color = super::faded(style.color, style.opacity);
                let scale = style.scale;
                let before = (a.as_str(), (from.0 * scale, y * scale));
                let after = (b.as_str(), (to.0 * scale, y * scale));
                assets.text.draw_change(
                    canvas,
                    before,
                    after,
                    theme::BODY,
                    scale,
                    color,
                    t,
                    rises(a, b),
                );
            }
            (Element::Counter(a, earlier), Element::Counter(b, later)) if a != b => {
                let color = super::faded(style.color, style.opacity);
                let scale = style.scale;
                let before = (a.as_str(), (from.0 * scale, y * scale));
                let after = (b.as_str(), (to.0 * scale, y * scale));
                let (size, rising) = (theme::BODY, later >= earlier);
                assets
                    .text
                    .draw_change(canvas, before, after, size, scale, color, t, rising);
            }
            (Element::Live(a, Some(before), width), Element::Live(b, Some(after), _))
                if a == b && before != after =>
            {
                self.paint_live_key(canvas, assets, style, x, y);
                let color = super::faded(style.color, style.opacity);
                let scale = style.scale;
                let mut placed = |value: &str| {
                    let taken = assets.text.measure(value, theme::CAPTION).0.min(*width);
                    ((x + width - taken) * scale, y * scale)
                };
                let (before_origin, after_origin) = (placed(before), placed(after));
                assets.text.draw_change(
                    canvas,
                    (before, before_origin),
                    (after, after_origin),
                    theme::CAPTION,
                    scale,
                    color,
                    t,
                    rises(before, after),
                );
            }
            (Element::Live(a, before, _), Element::Live(b, after, _))
                if a == b && before != after =>
            {
                self.paint_live_key(canvas, assets, style, x, y);
                old.paint_live_value(canvas, assets, &faded(1.0 - t), x, y);
                self.paint_live_value(canvas, assets, &faded(t), x, y);
            }
            (Element::Spread(old_left, old_right, _), Element::Spread(left, right, _)) => {
                let before = old.places(&mut assets.text, from.0, from.1);
                let after = self.places(&mut assets.text, to.0, to.1);
                left.paint_change(old_left, canvas, assets, style, t, before[0], after[0]);
                right.paint_change(old_right, canvas, assets, style, t, before[1], after[1]);
            }
            (Element::Row(a), Element::Row(b)) | (Element::Stack(a), Element::Stack(b)) => {
                let before = old.places(&mut assets.text, from.0, from.1);
                let after = self.places(&mut assets.text, to.0, to.1);
                let (was, is) = (old.ink(style), self.ink(style));
                // Icons change color along with their words.
                let words = was.zip(is).map(|(was, is)| mix(was, is, t)).or(is);
                for i in 0..a.len().max(b.len()) {
                    match (a.get(i), b.get(i)) {
                        (Some(a), Some(b)) => {
                            let (from, to) = (before[i], after[i]);
                            let style = b.beside(words, style);
                            b.paint_change(a, canvas, assets, &style, t, from, to);
                        }
                        (Some(a), None) => {
                            let (x, y) = before[i];
                            a.paint(canvas, assets, &a.beside(was, &faded(1.0 - t)), x, y);
                        }
                        (None, Some(b)) => {
                            let (x, y) = after[i];
                            b.paint(canvas, assets, &b.beside(is, &faded(t)), x, y);
                        }
                        (None, None) => {}
                    }
                }
            }
            (Element::Label(a), Element::Label(b))
            | (Element::Caption(a), Element::Caption(b))
            | (Element::Quiet(a), Element::Quiet(b))
            | (Element::Detail(a), Element::Detail(b))
            | (Element::Alert(a, _), Element::Alert(b, _))
                if words(a).eq(words(b)) =>
            {
                self.paint(canvas, assets, style, x, y)
            }
            (Element::Pair(a, before, _), Element::Pair(b, after, _))
                if a == b && words(before).eq(words(after)) =>
            {
                self.paint(canvas, assets, style, x, y)
            }
            _ if old == self => self.paint(canvas, assets, style, x, y),
            _ => {
                old.paint(canvas, assets, &faded(1.0 - t), x, y);
                self.paint(canvas, assets, &faded(t), x, y);
            }
        }
    }

    /// The color of the first words in this element.
    fn ink(&self, style: &Style) -> Option<u32> {
        match self {
            Element::Label(_)
            | Element::Title(_)
            | Element::Detail(_)
            | Element::Display(_)
            | Element::Rolling(_)
            | Element::RollingDisplay(_)
            | Element::Counter(..)
            | Element::Elapsed(..) => Some(style.color),
            Element::Caption(_) | Element::Quiet(_) | Element::Live(..) => Some(style.muted),
            Element::Alert(..) => Some(style.danger),
            Element::Row(parts) | Element::Stack(parts) | Element::Column(parts) => {
                parts.iter().find_map(|part| part.ink(style))
            }
            _ => None,
        }
    }

    /// An icon takes the exact color of the words beside it.
    fn beside(&self, words: Option<u32>, style: &Style) -> Style {
        let handle = matches!(self, Element::Leading(Icon::Grip));
        let icon = matches!(
            self,
            Element::Icon(_) | Element::SmallIcon(_) | Element::Leading(_) | Element::Badge(_)
        );
        match words.filter(|_| icon && !handle) {
            Some(ink) => Style {
                color: ink,
                symbol: ink,
                ..*style
            },
            None => *style,
        }
    }

    fn paint_live_key(
        &self,
        canvas: &mut PixmapMut,
        assets: &mut Assets,
        style: &Style,
        x: u32,
        y: u32,
    ) {
        let Element::Live(key, ..) = self else {
            return;
        };
        let scale = style.scale;
        let color = super::faded(style.muted, style.opacity);
        let (left, top) = (x * scale, y * scale);
        assets
            .text
            .draw(canvas, key, theme::CAPTION_MUTED, scale, color, left, top);
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        assets: &mut Assets,
        style: &Style,
        x: u32,
        y: u32,
    ) {
        let (width, height) = self.size(&mut assets.text);
        match self {
            Element::Leading(name) => {
                Element::SmallIcon(*name).paint(canvas, assets, style, x, y);
            }
            Element::Icon(name) | Element::SmallIcon(name) | Element::Badge(name) => {
                for (filled, opacity) in [(false, 1.0 - style.fill), (true, style.fill)] {
                    if opacity <= 0.0 {
                        continue;
                    }
                    let color = match self {
                        Element::SmallIcon(_) => style.symbol,
                        _ => style.color,
                    };
                    let image = assets.icons.get(*name, filled, width * style.scale, color);
                    let (x, y) = (x * style.scale, y * style.scale);
                    stamp(canvas, image, x, y, style.zoom, opacity * style.opacity);
                }
            }
            Element::Image(path, _) => {
                let size = width * style.scale;
                let image = path
                    .as_deref()
                    .and_then(|path| assets.icons.file(path, size));
                let image = match image {
                    Some(image) => image,
                    None => assets.icons.get(Icon::App, false, size, style.color),
                };
                let (x, y) = (x * style.scale, y * style.scale);
                stamp(canvas, image, x, y, style.zoom, style.opacity);
            }
            Element::Rule => {
                let color = super::faded(style.line, style.opacity);
                super::divider(canvas, x, y, height, true, color, style.scale);
            }
            Element::Thumbnail(image) => {
                paint_thumbnail(canvas, image.as_deref(), style, x, y);
            }
            Element::Preview(image) => {
                let frame = preview_frame(image, x, y);
                paint_fitted(canvas, image, frame, style);
                paint_outline(canvas, frame, style);
            }
            Element::Title(text) => {
                let scale = style.scale;
                assets.text.draw(
                    canvas,
                    text,
                    theme::TITLE,
                    scale,
                    super::faded(style.color, style.opacity),
                    x * scale,
                    y * scale,
                );
            }
            Element::Label(text) => {
                let scale = style.scale;
                assets.text.draw(
                    canvas,
                    text,
                    theme::BODY,
                    scale,
                    super::faded(style.color, style.opacity),
                    x * scale,
                    y * scale,
                );
            }
            Element::Caption(text) => {
                let scale = style.scale;
                assets.text.draw(
                    canvas,
                    text,
                    theme::CAPTION_MUTED,
                    scale,
                    super::faded(style.muted, style.opacity),
                    x * scale,
                    y * scale,
                );
            }
            Element::Quiet(text) => {
                let scale = style.scale;
                assets.text.draw(
                    canvas,
                    text,
                    theme::BODY_MUTED,
                    scale,
                    super::faded(style.muted, style.opacity),
                    x * scale,
                    y * scale,
                );
            }
            Element::Detail(text) => {
                let scale = style.scale;
                assets.text.draw(
                    canvas,
                    text,
                    theme::CAPTION,
                    scale,
                    super::faded(style.color, style.opacity),
                    x * scale,
                    y * scale,
                );
            }
            Element::Display(text) => {
                let scale = style.scale;
                assets.text.draw(
                    canvas,
                    text,
                    theme::DISPLAY,
                    scale,
                    super::faded(style.color, style.opacity),
                    x * scale,
                    y * scale,
                );
            }
            Element::Alert(text, size) => {
                let scale = style.scale;
                assets.text.draw(
                    canvas,
                    text,
                    *size,
                    scale,
                    super::faded(style.danger, style.opacity),
                    x * scale,
                    y * scale,
                );
            }
            Element::Spinner => {
                let color = super::faded(style.muted, style.opacity);
                spinner::paint(canvas, x, y, color, style.scale);
            }
            Element::RollingDisplay(value) => {
                Element::Display(value.clone()).paint(canvas, assets, style, x, y);
            }
            Element::Rolling(value) | Element::Counter(value, _) => {
                Element::Label(value.clone()).paint(canvas, assets, style, x, y);
            }
            Element::Elapsed(banked, since) => {
                let shown = hundredths(*banked, *since);
                Element::Label(shown).paint(canvas, assets, style, x, y);
            }
            Element::Live(..) => {
                self.paint_live_key(canvas, assets, style, x, y);
                self.paint_live_value(canvas, assets, style, x, y);
            }
            Element::Graph(_, trace, _) => {
                let area = Rect {
                    x,
                    y,
                    width,
                    height,
                };
                paint_graph(canvas, trace, trace.ceiling as f32, area, style);
            }
            Element::Pair(key, value, _) => {
                let scale = style.scale;
                let end = x + width - assets.text.measure(value, theme::CAPTION).0.min(width);
                assets.text.draw(
                    canvas,
                    key,
                    theme::CAPTION_MUTED,
                    scale,
                    super::faded(style.muted, style.opacity),
                    x * scale,
                    y * scale,
                );
                assets.text.draw(
                    canvas,
                    value,
                    theme::CAPTION,
                    scale,
                    super::faded(style.color, style.opacity),
                    end * scale,
                    y * scale,
                );
            }
            Element::Stack(children) => {
                let mut top = y;
                for child in children {
                    child.paint(canvas, assets, style, x, top);
                    top += child.size(&mut assets.text).1 + LINE_GAP;
                }
            }
            Element::Spread(left, right, _) => {
                let places = self.places(&mut assets.text, x, y);
                for (child, (x, y)) in [left, right].into_iter().zip(places) {
                    child.paint(canvas, assets, style, x, y);
                }
            }
            Element::Row(children) => {
                let mut left = x;
                for child in children {
                    let (w, h) = child.size(&mut assets.text);
                    let style = child.beside(self.ink(style), style);
                    child.paint(canvas, assets, &style, left, y + (height - h) / 2);
                    left += w + ICON_GAP;
                }
            }
            Element::Column(children) => {
                let mut top = y;
                for child in children {
                    let (w, h) = child.size(&mut assets.text);
                    let style = child.beside(self.ink(style), style);
                    child.paint(canvas, assets, &style, x + (width - w) / 2, top);
                    top += h + GAP;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_columns_add_their_gaps() {
        let text = &mut Text::default();
        let two = || vec![icon(Icon::Launcher), icon(Icon::Launcher)];
        assert_eq!(Element::Row(two()).size(text), (44, 18));
        assert_eq!(Element::Column(two()).size(text), (18, 40));
        assert_eq!(Element::Row(Vec::new()).size(text), (0, 0));
    }
}
