//! Phosphor icons, rasterized once per size and color.

use std::collections::HashMap;

use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};

pub struct Icon {
    regular: usvg::Tree,
    fill: usvg::Tree,
    cache: HashMap<(bool, u32, u32), Pixmap>,
}

impl Icon {
    pub fn launcher() -> Self {
        let parse = |svg: &str| {
            usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default())
                .expect("bundled icon is valid")
        };
        Self {
            regular: parse(include_str!("../../assets/icons/squares-four.svg")),
            fill: parse(include_str!("../../assets/icons/squares-four-fill.svg")),
            cache: HashMap::new(),
        }
    }

    /// `filled` picks the Fill weight, used for active controls.
    pub fn get(&mut self, filled: bool, size: u32, color: u32) -> resvg::tiny_skia::PixmapRef<'_> {
        let tree = if filled { &self.fill } else { &self.regular };
        self.cache
            .entry((filled, size, color))
            .or_insert_with(|| {
                let mut pixmap = Pixmap::new(size, size).expect("icon size is not zero");
                let scale = size as f32 / tree.size().width();
                resvg::render(
                    tree,
                    Transform::from_scale(scale, scale),
                    &mut pixmap.as_mut(),
                );
                // Keep the shape, replace the color (premultiplied).
                let tint = super::skia(color).to_color_u8();
                let channels = [tint.red(), tint.green(), tint.blue()];
                for pixel in pixmap.data_mut().chunks_exact_mut(4) {
                    let alpha = pixel[3] as u16;
                    for (out, channel) in pixel.iter_mut().zip(channels) {
                        *out = (channel as u16 * alpha / 255) as u8;
                    }
                }
                pixmap
            })
            .as_ref()
    }
}
