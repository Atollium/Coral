//! All text: shaped by cosmic-text, rasterized by swash, darkened and blended
//! by Clearstem. Geist first; other scripts and emoji come from system fonts.

use std::{collections::HashMap, sync::Arc};

use super::theme;

use clearstem::{
    blend_srgb_with_mode, compute_darkening, swash_ext::apply_darkening, CoverageLut,
    DarkeningParams, Mode,
};
use cosmic_text::{
    fontdb, Attrs, Buffer, CacheKey, Family, FontSystem, LayoutGlyph, Metrics, Shaping, Wrap,
};
use resvg::tiny_skia::PixmapMut;
use swash::{
    scale::{
        image::{Content, Image},
        Render, ScaleContext, Source, StrikeWith,
    },
    zeno::Vector,
    FontRef,
};

const SANS: &[u8] = include_bytes!("../../assets/fonts/Geist-Regular.ttf");
const MONO: &[u8] = include_bytes!("../../assets/fonts/GeistMono-Regular.ttf");
/// Shaped strings kept before starting over, so changing text cannot pile up.
const LINES: usize = 256;

/// The bundled fonts go in first, so they win over installed copies.
fn fonts() -> FontSystem {
    let mut db = fontdb::Database::new();
    for font in [SANS, MONO] {
        db.load_font_source(fontdb::Source::Binary(Arc::new(font)));
    }
    db.load_system_fonts();
    db.set_sans_serif_family("Geist");
    db.set_monospace_family("Geist Mono");
    // Only picks between the Chinese, Japanese and Korean forms of a character.
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let locale = locale
        .split('.')
        .next()
        .unwrap_or_default()
        .replace('_', "-");
    let locale = match locale.split('-').next() {
        Some(language @ ("ja" | "ko")) => language.to_string(),
        _ => locale,
    };
    FontSystem::new_with_locale_and_db(locale, db)
}

struct Line {
    glyphs: Vec<LayoutGlyph>,
    width: f32,
}

pub struct Text {
    fonts: FontSystem,
    context: ScaleContext,
    lut: CoverageLut,
    /// Shaped text by size in logical pixels, then string, so that looking
    /// one up copies nothing.
    lines: HashMap<u32, HashMap<String, Line>>,
    /// Glyph images by font, glyph, size and subpixel position.
    glyphs: HashMap<(CacheKey, bool), Option<Image>>,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            fonts: fonts(),
            context: ScaleContext::new(),
            lut: CoverageLut::new(Mode::CoreText),
            lines: HashMap::new(),
            glyphs: HashMap::new(),
        }
    }
}

/// Ascent and descent of Geist, which set the line box even when another font
/// draws some of the glyphs.
fn line_box(size: f32) -> (f32, f32) {
    let font = FontRef::from_index(SANS, 0).expect("bundled font is valid");
    let metrics = font.metrics(&[]).scale(size);
    (metrics.ascent, metrics.descent)
}

impl Text {
    /// Applies kerning, ligatures, text direction and font fallback.
    fn shape(&mut self, text: &str, size: u32) -> &Line {
        let cached = |lines: &HashMap<u32, HashMap<String, Line>>| {
            lines.get(&size).is_some_and(|sized| sized.contains_key(text))
        };
        if !cached(&self.lines) {
            if self.lines.values().map(HashMap::len).sum::<usize>() >= LINES {
                self.lines.clear();
            }
            let line = self.lay_out(text, size);
            let sized = self.lines.entry(size).or_default();
            sized.insert(text.to_string(), line);
        }
        &self.lines[&size][text]
    }

    fn lay_out(&mut self, text: &str, size: u32) -> Line {
        let fonts = &mut self.fonts;
        let size = size as f32;
        let mut buffer = Buffer::new(fonts, Metrics::new(size, size));
        buffer.set_wrap(Wrap::None);
        buffer.set_size(None, None);
        buffer.set_text(
            // Labels are one line.
            &text.replace(['\n', '\r'], " "),
            &Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(fonts, false);
        buffer.layout_runs().next().map_or(
            Line {
                glyphs: Vec::new(),
                width: 0.0,
            },
            |run| Line {
                glyphs: run.glyphs.to_vec(),
                width: run.line_w,
            },
        )
    }

    /// Width and line height in logical pixels.
    pub fn measure(&mut self, text: &str, style: theme::Type) -> (u32, u32) {
        let size = style.size;
        let (ascent, descent) = line_box(size as f32);
        (
            self.shape(text, size).width.ceil() as u32,
            (ascent + descent).ceil() as u32,
        )
    }

    /// `text` cut with an ellipsis so it is at most `max` logical pixels wide.
    pub fn truncate(&mut self, text: &str, max: u32) -> String {
        self.truncate_at(text, max, theme::BODY)
    }

    pub fn truncate_at(&mut self, text: &str, max: u32, style: theme::Type) -> String {
        // Far more than fits, so a huge title is not shaped whole.
        let chars: Vec<char> = text.chars().take(200).collect();
        if chars.len() == text.chars().count() && self.measure(text, style).0 <= max {
            return text.to_string();
        }
        let cut = |n: usize| chars[..n].iter().chain(&['…']).collect::<String>();
        let (mut low, mut high) = (0, chars.len());
        while low < high {
            let mid = (low + high).div_ceil(2);
            if self.measure(&cut(mid), style).0 <= max {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        cut(low)
    }

    /// Draws with the top left corner at (x, y), in physical pixels, over
    /// whatever is already on the canvas. `size` is in logical pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        canvas: &mut PixmapMut,
        text: &str,
        style: theme::Type,
        scale: u32,
        color: u32,
        x: u32,
        y: u32,
    ) {
        let size = style.size;
        self.shape(text, size);
        let Self {
            fonts,
            context,
            lut,
            lines,
            glyphs,
        } = self;
        let Some(line) = lines.get(&size).and_then(|sized| sized.get(text)) else {
            return;
        };
        let baseline = y as f32 + line_box((size * scale) as f32).0.round();
        let [alpha, r, g, b] = color.to_be_bytes();

        let (width, height) = (canvas.width() as i32, canvas.height() as i32);
        let pixels = canvas.data_mut().as_chunks_mut::<4>().0;
        let light = 299 * r as u32 + 587 * g as u32 + 114 * b as u32 > 128_000;

        for glyph in &line.glyphs {
            let glyph = glyph.physical((x as f32, baseline), scale as f32);
            let image = glyphs
                .entry((glyph.cache_key, light))
                .or_insert_with(|| rasterize(fonts, context, glyph.cache_key, light));
            let Some(image) = image else {
                continue;
            };
            let left = glyph.x + image.placement.left;
            let top = glyph.y - image.placement.top;
            for row in 0..image.placement.height {
                for column in 0..image.placement.width {
                    let (px, py) = (left + column as i32, top + row as i32);
                    if px < 0 || py < 0 || px >= width || py >= height {
                        continue;
                    }
                    let i = (row * image.placement.width + column) as usize;
                    // The canvas is BGRA, as Wayland wants it.
                    let pixel = &mut pixels[(py * width + px) as usize];
                    let under = [pixel[2], pixel[1], pixel[0]];
                    let [r, g, b] = match image.content {
                        // Emoji keep their own colors.
                        Content::Color => {
                            let source = &image.data[i * 4..i * 4 + 4];
                            let alpha = source[3] as u32;
                            std::array::from_fn(|c| {
                                let mixed =
                                    source[c] as u32 * alpha + under[c] as u32 * (255 - alpha);
                                ((mixed + 127) / 255) as u8
                            })
                        }
                        _ => {
                            let coverage = image.data[i] as u32 * alpha as u32 / 255;
                            blend_srgb_with_mode(lut, [r, g, b], under, coverage as u8)
                        }
                    };
                    *pixel = [b, g, r, 255];
                }
            }
        }
    }
}

fn rasterize(
    fonts: &mut FontSystem,
    context: &mut ScaleContext,
    key: CacheKey,
    light: bool,
) -> Option<Image> {
    let font = fonts.get_font(key.font_id, key.font_weight)?;
    let ppem = f32::from_bits(key.font_size_bits);
    let mut scaler = context
        .builder(font.as_swash())
        .size(ppem)
        // Variable system fonts may default to another weight.
        .variations([("wght", theme::WEIGHT)])
        .build();
    let mut darkening = compute_darkening(&DarkeningParams::DEFAULT, ppem, theme::WEIGHT, 1);
    let strength = if light { 0.0 } else { 0.5 };
    darkening.sx *= strength;
    darkening.sy *= strength;
    let mut render = Render::new(&[
        Source::ColorOutline(0),
        Source::ColorBitmap(StrikeWith::BestFit),
        Source::Outline,
    ]);
    render.offset(Vector::new(key.x_bin.as_float(), key.y_bin.as_float()));
    apply_darkening(&mut render, darkening).render(&mut scaler, key.glyph_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_marks_the_canvas_within_its_width() {
        let mut text = Text::default();
        let (width, height) = text.measure("Coral", theme::BODY);
        let mut data = vec![0; 100 * 30 * 4];
        let mut canvas = PixmapMut::from_bytes(&mut data, 100, 30).unwrap();
        text.draw(&mut canvas, "Coral", theme::BODY, 1, 0xffff_ffff, 0, 0);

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

    #[test]
    fn kerns_and_uses_the_bundled_fonts() {
        let mut text = Text::default();
        let apart = text.shape("A", 100).width + text.shape("V", 100).width;
        assert!(text.shape("AV", 100).width < apart);

        for (family, name) in [
            (fontdb::Family::SansSerif, "Geist"),
            (fontdb::Family::Monospace, "Geist Mono"),
        ] {
            let query = fontdb::Query {
                families: &[family],
                ..Default::default()
            };
            let id = text.fonts.db().query(&query).expect("bundled font");
            let face = text.fonts.db().face(id).unwrap();
            assert_eq!(face.families[0].0, name);
            assert!(matches!(face.source, fontdb::Source::Binary(_)));
        }
    }
}
