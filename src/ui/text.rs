use std::{collections::HashMap, ops::Range, sync::Arc};

use super::theme;

use clearstem::{
    blend_srgb_with_mode, compute_darkening, swash_ext::apply_darkening, CoverageLut,
    DarkeningParams, Mode,
};
use cosmic_text::{
    fontdb, Attrs, Buffer, CacheKey, Family, FeatureTag, FontFeatures, FontSystem, LayoutGlyph,
    Metrics, Shaping, Weight, Wrap,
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

const SANS: &[u8] = include_bytes!("../../assets/fonts/HankenGrotesk-Regular.ttf");
const HEADING: &[u8] = include_bytes!("../../assets/fonts/HankenGrotesk-Medium.ttf");
const MONO: &[u8] = include_bytes!("../../assets/fonts/GeistMono-Regular.ttf");
const LINES: usize = 256;
const ROLL_TRAVEL: f32 = 0.25;
const ROLL_FADE_SHARE: f32 = 0.35;
const TABULAR_FIGURES: FeatureTag = FeatureTag::new(b"tnum");

fn fonts() -> FontSystem {
    let mut db = fontdb::Database::new();
    for font in [SANS, HEADING, MONO] {
        db.load_font_source(fontdb::Source::Binary(Arc::new(font)));
    }
    db.load_system_fonts();
    db.set_sans_serif_family("Hanken Grotesk");
    db.set_monospace_family("Geist Mono");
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
    lines: HashMap<u32, HashMap<String, Line>>,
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

fn line_box(size: f32) -> (f32, f32) {
    let font = FontRef::from_index(SANS, 0).expect("bundled font is valid");
    let metrics = font.metrics(&[]).scale(size);
    (metrics.ascent, metrics.descent)
}

impl Text {
    fn shape(&mut self, text: &str, size: u32) -> &Line {
        let cached = |lines: &HashMap<u32, HashMap<String, Line>>| {
            lines
                .get(&size)
                .is_some_and(|sized| sized.contains_key(text))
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
        let (size, heavy) = theme::Type::parts(size);
        let weight = if heavy {
            Weight::MEDIUM
        } else {
            Weight::NORMAL
        };
        let size = size as f32;
        let mut buffer = Buffer::new(fonts, Metrics::new(size, size));
        buffer.set_wrap(Wrap::None);
        buffer.set_size(None, None);
        let mut features = FontFeatures::new();
        features.enable(TABULAR_FIGURES);
        buffer.set_text(
            &text.replace(['\n', '\r'], " "),
            &Attrs::new()
                .family(Family::SansSerif)
                .weight(weight)
                .font_features(features),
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

    pub fn measure(&mut self, text: &str, style: theme::Type) -> (u32, u32) {
        let size = style.size;
        let (ascent, descent) = line_box(size as f32);
        (
            self.shape(text, style.key()).width.ceil() as u32,
            (ascent + descent).ceil() as u32,
        )
    }

    pub fn truncate(&mut self, text: &str, max: u32) -> String {
        self.truncate_at(text, max, theme::BODY)
    }

    pub fn truncate_at(&mut self, text: &str, max: u32, style: theme::Type) -> String {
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
        let still = |_: &LayoutGlyph| Some(Shift::NONE);
        let rows = 0..canvas.height() as i32;
        self.draw_glyphs(canvas, text, style, scale, color, (x, y), rows, still);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_change(
        &mut self,
        canvas: &mut PixmapMut,
        (before, before_origin): (&str, (u32, u32)),
        (after, after_origin): (&str, (u32, u32)),
        style: theme::Type,
        scale: u32,
        color: u32,
        progress: f32,
        rising: bool,
    ) {
        let key = style.key();
        let old: Vec<_> = self
            .shape(before, key)
            .glyphs
            .iter()
            .map(|glyph| (from_end(before, glyph.start), glyph.x))
            .collect();
        let new: Vec<_> = self
            .shape(after, key)
            .glyphs
            .iter()
            .map(|glyph| (glyph.start, from_end(after, glyph.start), glyph.x))
            .collect();
        let (ascent, descent) = line_box((style.size * scale) as f32);
        let height = (ascent + descent).ceil();
        let travel = height * ROLL_TRAVEL;
        let top = after_origin.1 as i32;
        let rows = top..top + height as i32;
        let toward = if rising { 1.0 } else { -1.0 };
        let apart = before_origin.0 as f32 - after_origin.0 as f32;
        let faded_in = (progress / ROLL_FADE_SHARE).min(1.0);

        for &(start, place, x) in &new {
            let only = |right: f32, down: f32, opacity: f32| {
                move |glyph: &LayoutGlyph| {
                    (glyph.start == start).then_some(Shift {
                        right,
                        down,
                        opacity,
                    })
                }
            };
            if let Some(&(_, old_x)) = old.iter().find(|(other, _)| *other == place) {
                let right = (apart + (old_x - x) * scale as f32) * (1.0 - progress);
                let kept = only(right, 0.0, 1.0);
                self.draw_glyphs(
                    canvas,
                    after,
                    style,
                    scale,
                    color,
                    after_origin,
                    rows.clone(),
                    kept,
                );
                continue;
            }
            let entering = only(0.0, toward * travel * (1.0 - progress), faded_in);
            self.draw_glyphs(
                canvas,
                after,
                style,
                scale,
                color,
                after_origin,
                rows.clone(),
                entering,
            );
        }

        let leaving = |glyph: &LayoutGlyph| {
            let place = from_end(before, glyph.start);
            let stays = new.iter().any(|(_, other, _)| *other == place);
            (!stays).then_some(Shift {
                right: 0.0,
                down: -toward * travel * progress,
                opacity: 1.0 - faded_in,
            })
        };
        self.draw_glyphs(
            canvas,
            before,
            style,
            scale,
            color,
            before_origin,
            rows,
            leaving,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_glyphs(
        &mut self,
        canvas: &mut PixmapMut,
        text: &str,
        style: theme::Type,
        scale: u32,
        color: u32,
        origin: (u32, u32),
        rows: Range<i32>,
        place: impl Fn(&LayoutGlyph) -> Option<Shift>,
    ) {
        let size = style.size;
        let key = style.key();
        self.shape(text, key);
        let Self {
            fonts,
            context,
            lut,
            lines,
            glyphs,
        } = self;
        let Some(line) = lines.get(&key).and_then(|sized| sized.get(text)) else {
            return;
        };
        let baseline = origin.1 as f32 + line_box((size * scale) as f32).0.round();
        let [opaque, r, g, b] = color.to_be_bytes();

        let (width, height) = (canvas.width() as i32, canvas.height() as i32);
        let pixels = canvas.data_mut().as_chunks_mut::<4>().0;
        let light = 299 * r as u32 + 587 * g as u32 + 114 * b as u32 > 128_000;

        for glyph in &line.glyphs {
            let Some(shift) = place(glyph) else {
                continue;
            };
            let alpha = (f32::from(opaque) * shift.opacity.clamp(0.0, 1.0)) as u8;
            let offset = (origin.0 as f32 + shift.right, baseline + shift.down);
            let glyph = glyph.physical(offset, scale as f32);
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
                    if px < 0 || py < 0 || px >= width || py >= height || !rows.contains(&py) {
                        continue;
                    }
                    let i = (row * image.placement.width + column) as usize;
                    let pixel = &mut pixels[(py * width + px) as usize];
                    let under = [pixel[2], pixel[1], pixel[0]];
                    let [r, g, b] = match image.content {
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

#[derive(Clone, Copy)]
struct Shift {
    right: f32,
    down: f32,
    opacity: f32,
}

impl Shift {
    const NONE: Self = Self {
        right: 0.0,
        down: 0.0,
        opacity: 1.0,
    };
}

fn from_end(text: &str, start: usize) -> (usize, Option<char>) {
    let rest = &text[start..];
    (rest.chars().count(), rest.chars().next())
}

pub fn rises(before: &str, after: &str) -> bool {
    amount(after) >= amount(before)
}

fn amount(text: &str) -> f64 {
    let number: String = text
        .chars()
        .skip_while(|character| !character.is_ascii_digit())
        .take_while(|character| character.is_ascii_digit() || matches!(character, '.' | ':'))
        .collect();
    number.split(':').fold(0.0, |total, part| {
        total * 60.0 + part.parse().unwrap_or(0.0)
    })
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
    fn a_time_counting_down_does_not_rise() {
        assert!(!rises("04:59", "04:58"));
        assert!(!rises("1:00:00", "59:59"));
        assert!(rises("00:59", "01:00"));
    }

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
            (fontdb::Family::SansSerif, "Hanken Grotesk"),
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
