//! What goes inside a component: icons, arranged in rows and columns.

use std::path::PathBuf;

use resvg::tiny_skia::{PixmapMut, PixmapPaint, Transform};

use super::{icon::Icon, text::Text, Assets};

const ICON: u32 = 20;
const IMAGE: u32 = 24;
const GAP: u32 = 4;
const TEXT: u32 = 14;

pub enum Element {
    Icon(Icon),
    Label(String),
    /// An icon file in its own colors, such as an app's.
    Image(Option<PathBuf>),
    Row(Vec<Element>),
    #[allow(dead_code)]
    Column(Vec<Element>),
}

pub fn icon(name: Icon) -> Element {
    Element::Icon(name)
}

pub fn label(text: &str) -> Element {
    Element::Label(text.into())
}

pub fn image(path: Option<PathBuf>) -> Element {
    Element::Image(path)
}

/// What every element is painted with.
pub struct Style {
    pub color: u32,
    /// Active controls use the Fill icon weight. 0 is Regular, 1 is Fill, and
    /// in between the two cross-fade.
    pub fill: f32,
    pub scale: u32,
}

impl Element {
    /// Width and height in logical pixels.
    pub fn size(&self, text: &mut Text) -> (u32, u32) {
        match self {
            Element::Icon(_) => (ICON, ICON),
            Element::Image(_) => (IMAGE, IMAGE),
            Element::Label(label) => text.measure(label, TEXT),
            Element::Row(children) => {
                children
                    .iter()
                    .enumerate()
                    .fold((0, 0), |(width, height), (i, child)| {
                        let (w, h) = child.size(text);
                        let gap = if i == 0 { 0 } else { GAP };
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

    /// Paints with the top left corner at (x, y). Children are centered
    /// across the direction of their row or column.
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
            Element::Icon(name) => {
                for (filled, opacity) in [(false, 1.0 - style.fill), (true, style.fill)] {
                    if opacity <= 0.0 {
                        continue;
                    }
                    canvas.draw_pixmap(
                        (x * style.scale) as i32,
                        (y * style.scale) as i32,
                        assets
                            .icons
                            .get(*name, filled, ICON * style.scale, style.color),
                        &PixmapPaint {
                            opacity,
                            ..PixmapPaint::default()
                        },
                        Transform::identity(),
                        None,
                    );
                }
            }
            Element::Image(path) => {
                let size = IMAGE * style.scale;
                let image = path
                    .as_deref()
                    .and_then(|path| assets.icons.file(path, size));
                // A generic window stands in for a missing or broken icon.
                let image = match image {
                    Some(image) => image,
                    None => assets.icons.get(Icon::App, false, size, style.color),
                };
                canvas.draw_pixmap(
                    (x * style.scale) as i32,
                    (y * style.scale) as i32,
                    image,
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
            Element::Label(text) => {
                let scale = style.scale;
                assets
                    .text
                    .draw(canvas, text, TEXT, scale, style.color, x * scale, y * scale);
            }
            Element::Row(children) => {
                let mut left = x;
                for child in children {
                    let (w, h) = child.size(&mut assets.text);
                    child.paint(canvas, assets, style, left, y + (height - h) / 2);
                    left += w + GAP;
                }
            }
            Element::Column(children) => {
                let mut top = y;
                for child in children {
                    let (w, h) = child.size(&mut assets.text);
                    child.paint(canvas, assets, style, x + (width - w) / 2, top);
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
        assert_eq!(Element::Row(two()).size(text), (44, 20));
        assert_eq!(Element::Column(two()).size(text), (20, 44));
        assert_eq!(Element::Row(Vec::new()).size(text), (0, 0));
    }
}
