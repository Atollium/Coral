//! All text: Geist, rasterized by swash, darkened and blended by Clearstem.
//!
//! One glyph per character. Emoji and complex scripts need shaping and font
//! fallback, which is not here yet.

use std::collections::HashMap;

use clearstem::{
    blend_srgb_with_mode, compute_darkening, swash_ext::apply_darkening, CoverageLut,
    DarkeningParams, Mode,
};
use resvg::tiny_skia::PixmapMut;
use swash::{
    scale::{image::Image, Render, ScaleContext, Source},
    FontRef, GlyphId,
};

const FONT: &[u8] = include_bytes!("../../assets/fonts/Geist-Regular.ttf");
const WEIGHT: f32 = 400.0;

fn font() -> FontRef<'static> {
    FontRef::from_index(FONT, 0).expect("bundled font is valid")
}

/// Width and line height in logical pixels.
pub fn measure(text: &str, size: u32) -> (u32, u32) {
    let font = font();
    let metrics = font.metrics(&[]).scale(size as f32);
    let advances = font.glyph_metrics(&[]).scale(size as f32);
    let width: f32 = text
        .chars()
        .map(|c| advances.advance_width(font.charmap().map(c)))
        .sum();
    (
        width.ceil() as u32,
        (metrics.ascent + metrics.descent).ceil() as u32,
    )
}

pub struct Text {
    context: ScaleContext,
    lut: CoverageLut,
    /// Glyph masks by glyph and size in physical pixels.
    cache: HashMap<(GlyphId, u32), Option<Image>>,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            context: ScaleContext::new(),
            lut: CoverageLut::new(Mode::CoreText),
            cache: HashMap::new(),
        }
    }
}

impl Text {
    /// Draws with the top left corner at (x, y), in physical pixels, over
    /// whatever is already on the canvas.
    pub fn draw(
        &mut self,
        canvas: &mut PixmapMut,
        text: &str,
        size: u32,
        color: u32,
        x: u32,
        y: u32,
    ) {
        let font = font();
        let ppem = size as f32;
        let baseline = y as i32 + font.metrics(&[]).scale(ppem).ascent.round() as i32;
        let advances = font.glyph_metrics(&[]).scale(ppem);
        let [_, r, g, b] = color.to_be_bytes();

        let (width, height) = (canvas.width() as i32, canvas.height() as i32);
        let pixels = canvas.data_mut().as_chunks_mut::<4>().0;
        let mut pen = x as f32;

        for c in text.chars() {
            let glyph = font.charmap().map(c);
            let context = &mut self.context;
            let image = self.cache.entry((glyph, size)).or_insert_with(|| {
                let mut scaler = context.builder(font).size(ppem).build();
                let darkening = compute_darkening(&DarkeningParams::DEFAULT, ppem, WEIGHT, 1);
                let mut render = Render::new(&[Source::Outline]);
                apply_darkening(&mut render, darkening).render(&mut scaler, glyph)
            });

            if let Some(image) = image {
                let left = pen.round() as i32 + image.placement.left;
                let top = baseline - image.placement.top;
                for (i, &alpha) in image.data.iter().enumerate() {
                    let px = left + (i as u32 % image.placement.width) as i32;
                    let py = top + (i as u32 / image.placement.width) as i32;
                    if px < 0 || py < 0 || px >= width || py >= height {
                        continue;
                    }
                    // The canvas is BGRA, as Wayland wants it.
                    let pixel = &mut pixels[(py * width + px) as usize];
                    let under = [pixel[2], pixel[1], pixel[0]];
                    let [r, g, b] = blend_srgb_with_mode(&self.lut, [r, g, b], under, alpha);
                    *pixel = [b, g, r, 255];
                }
            }
            pen += advances.advance_width(glyph);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_marks_the_canvas_within_its_width() {
        let (width, height) = measure("Coral", 14);
        let mut data = vec![0; 100 * 30 * 4];
        let mut canvas = PixmapMut::from_bytes(&mut data, 100, 30).unwrap();
        Text::default().draw(&mut canvas, "Coral", 14, 0xffff_ffff, 0, 0);

        let marked: Vec<_> = data
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, pixel)| pixel[0] > 0)
            .map(|(i, _)| (i as u32 % 100, i as u32 / 100))
            .collect();
        assert!(!marked.is_empty());
        assert!(marked.iter().all(|&(x, y)| x <= width && y <= height));
    }
}
