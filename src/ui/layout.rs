//! What goes inside a component: icons, arranged in rows and columns.

use resvg::tiny_skia::{PixmapMut, PixmapPaint, Transform};

use super::{icon::Icon, text::measure, Assets};

const ICON: u32 = 20;
const GAP: u32 = 4;
const TEXT: u32 = 14;

pub enum Element {
    Icon(Icon),
    Label(String),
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

/// What every element is painted with.
pub struct Style {
    pub color: u32,
    /// Active controls use the Fill icon weight.
    pub filled: bool,
    pub scale: u32,
}

impl Element {
    /// Width and height in logical pixels.
    pub fn size(&self) -> (u32, u32) {
        match self {
            Element::Icon(_) => (ICON, ICON),
            Element::Label(text) => measure(text, TEXT),
            Element::Row(children) => {
                let sizes = children.iter().map(Element::size);
                let gaps = GAP * children.len().saturating_sub(1) as u32;
                (
                    sizes.clone().map(|s| s.0).sum::<u32>() + gaps,
                    sizes.map(|s| s.1).max().unwrap_or(0),
                )
            }
            Element::Column(children) => {
                let sizes = children.iter().map(Element::size);
                let gaps = GAP * children.len().saturating_sub(1) as u32;
                (
                    sizes.clone().map(|s| s.0).max().unwrap_or(0),
                    sizes.map(|s| s.1).sum::<u32>() + gaps,
                )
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
        let (width, height) = self.size();
        match self {
            Element::Icon(name) => {
                canvas.draw_pixmap(
                    (x * style.scale) as i32,
                    (y * style.scale) as i32,
                    assets
                        .icons
                        .get(*name, style.filled, ICON * style.scale, style.color),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
            Element::Label(text) => {
                let scale = style.scale;
                assets.text.draw(
                    canvas,
                    text,
                    TEXT * scale,
                    style.color,
                    x * scale,
                    y * scale,
                );
            }
            Element::Row(children) => {
                let mut left = x;
                for child in children {
                    let (w, h) = child.size();
                    child.paint(canvas, assets, style, left, y + (height - h) / 2);
                    left += w + GAP;
                }
            }
            Element::Column(children) => {
                let mut top = y;
                for child in children {
                    let (w, h) = child.size();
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
        let two = || vec![icon(Icon::Launcher), icon(Icon::Launcher)];
        assert_eq!(Element::Row(two()).size(), (44, 20));
        assert_eq!(Element::Column(two()).size(), (20, 44));
        assert_eq!(Element::Row(Vec::new()).size(), (0, 0));
    }
}
