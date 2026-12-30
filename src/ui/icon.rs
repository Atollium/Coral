//! Phosphor icons, rasterized once per weight, size and color.

use std::collections::HashMap;

use resvg::{
    tiny_skia::{Pixmap, PixmapRef, Transform},
    usvg,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Launcher,
}

impl Icon {
    fn svg(self, filled: bool) -> &'static str {
        match (self, filled) {
            (Icon::Launcher, false) => include_str!("../../assets/icons/squares-four.svg"),
            (Icon::Launcher, true) => include_str!("../../assets/icons/squares-four-fill.svg"),
        }
    }
}

#[derive(Default)]
pub struct Icons {
    cache: HashMap<(Icon, bool, u32, u32), Pixmap>,
}

impl Icons {
    /// `filled` picks the Fill weight, used for active controls.
    pub fn get(&mut self, icon: Icon, filled: bool, size: u32, color: u32) -> PixmapRef<'_> {
        self.cache
            .entry((icon, filled, size, color))
            .or_insert_with(|| rasterize(icon.svg(filled), size, color))
            .as_ref()
    }
}

fn rasterize(svg: &str, size: u32, color: u32) -> Pixmap {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default())
        .expect("bundled icon is valid");
    let mut pixmap = Pixmap::new(size, size).expect("icon size is not zero");
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // Keep the shape, replace the color (premultiplied).
    let tint = super::skia(color).to_color_u8();
    let channels = [tint.red(), tint.green(), tint.blue()];
    for pixel in pixmap.data_mut().as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u16;
        for (out, channel) in pixel.iter_mut().zip(channels) {
            *out = (channel as u16 * alpha / 255) as u8;
        }
    }
    pixmap
}
