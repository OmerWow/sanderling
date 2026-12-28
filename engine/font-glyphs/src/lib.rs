//! Loads the glyphs of fonts and turns them into pixels, as FreeType does.
//!
//! Lengths are whole numbers, 64 for each pixel, and y goes up.

#![forbid(unsafe_code)]

mod bitmap;
mod fixed;
mod outline;
mod raster;

use std::sync::Arc;

use parking_lot::Mutex;
use skrifa::font::Variation;
use skrifa::font::glyph::bitmap::{BitmapGlyph, BitmapSource, Strike};
use skrifa::font::glyph::outline::DrawMemory;
use skrifa::raw::TableProvider;
use skrifa::raw::types::Tag;
use skrifa::{Font, GlyphId, HintOptions, RasterTarget, ScalerFont};

pub use bitmap::{Bitmap, BitmapPixels};
pub use outline::{Bounds, Outline, Point, Transform};

/// How outlines are fitted to pixels, which makes small text sharper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hinting {
    None,
    /// Up and down only, by looking at the outline.
    #[default]
    Light,
    /// By the instructions in the font, if it has some.
    Normal,
    /// The same for screens whose pixels are made of three next to each other.
    Lcd,
    /// The same for three above each other.
    VerticalLcd,
    /// For text without shades of gray.
    Mono,
}

/// Which way to fit outlines is allowed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hinter {
    #[default]
    Best,
    /// Never by the instructions in the font.
    Automatic,
    /// Only by the instructions in the font.
    Font,
}

/// The size to load a glyph in, 64 for each pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub x: i32,
    pub y: i32,
}

impl Size {
    pub fn from_pixels(x: f64, y: f64) -> Self {
        let fixed = |pixels: f64| (pixels * 64.0 + 0.5) as i32;
        Self {
            x: fixed(x),
            y: fixed(y),
        }
    }
}

/// How to load a glyph.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub size: Size,
    pub hinting: Hinting,
    pub hinter: Hinter,
    /// Whether a picture may be used, if the font has one in exactly this size.
    pub bitmaps: bool,
}

pub enum Glyph {
    Outline {
        outline: Outline,
        advance: i32,
    },
    Bitmap {
        bitmap: Bitmap,
        advance: i32,
        /// The size that the picture was made for, in pixels.
        size: u16,
    },
}

/// What a font says about its lines, in its own units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineMetrics {
    pub units_per_em: u16,
    pub ascent: i32,
    /// Below zero.
    pub descent: i32,
    /// From one line to the next.
    pub height: i32,
    pub max_advance: i32,
    pub underline_position: i32,
    pub underline_thickness: i32,
}

/// The same for one of the sizes of a font of pictures, 64 for each pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StrikeMetrics {
    pub ascent: i32,
    pub descent: i32,
    pub height: i32,
    pub max_advance: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ScalerKey {
    size: i32,
    hinting: Hinting,
    hinter: Hinter,
}

/// A font, at one place in its design space if it is variable.
pub struct Face {
    font: Font,
    is_scalable: bool,
    /// Preparing a font for a size takes a while. The last one used comes last.
    scalers: Mutex<Vec<(ScalerKey, Arc<ScalerFont>)>>,
}

impl std::fmt::Debug for Face {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Face").finish_non_exhaustive()
    }
}

impl Face {
    const MOST_SCALERS: usize = 16;

    /// The lower half of `index` says which font of a collection to use, and the upper half which
    /// of its named instances, starting with one.
    pub fn new(data: Arc<dyn AsRef<[u8]> + Send + Sync>, index: u32) -> Option<Self> {
        let font = Font::new(skrifa::font::Blob::Shared(data), index & 0xffff)?;
        Some(Self::from_font(match index >> 16 {
            0 => font,
            instance => font.instance_builder().named_instance(instance - 1).build(),
        }))
    }

    pub fn from_font(font: Font) -> Self {
        // Fonts with this table have outlines only for programs that do not know it.
        let is_scalable = font.outline_glyphs().source().is_some()
            && font.bitmap_strikes().source() != Some(BitmapSource::Sbix);
        Self {
            font,
            is_scalable,
            scalers: Mutex::default(),
        }
    }

    /// The same font with other settings. Axes that are not named get their default.
    pub fn with_variations(&self, variations: impl IntoIterator<Item = (Tag, f32)>) -> Self {
        let variations = variations
            .into_iter()
            .map(|(tag, value)| Variation { tag, value });
        Self::from_font(self.font.instance_builder().variations(variations).build())
    }

    pub fn font(&self) -> &Font {
        &self.font
    }

    /// Whether glyphs can have any size.
    pub fn is_scalable(&self) -> bool {
        self.is_scalable
    }

    /// Whether some glyphs may be pictures.
    pub fn has_bitmaps(&self) -> bool {
        self.strikes().next().is_some()
    }

    pub fn has_color(&self) -> bool {
        let source = self.font.bitmap_strikes().source();
        matches!(source, Some(BitmapSource::Sbix | BitmapSource::Cbdt))
            || self.font.tables().colr().is_ok()
    }

    pub fn glyph_index(&self, character: char) -> Option<u32> {
        let glyph = self.font.charmap().map_unicode(character)?;
        Some(glyph.to_u32())
    }

    /// What to multiply lengths in units of the font with for text of this size, with 16 bits after
    /// the point.
    pub fn scale(&self, size: i32) -> i32 {
        fixed::div(size, self.font.units_per_em().into())
    }

    pub fn line_metrics(&self) -> LineMetrics {
        let tables = self.font.tables();
        let mut metrics = LineMetrics {
            units_per_em: self.font.units_per_em(),
            ..Default::default()
        };
        let os2 = tables.os2().ok();
        let set_lines = |metrics: &mut LineMetrics, ascent: i32, descent: i32, gap: i32| {
            metrics.ascent = ascent;
            metrics.descent = descent;
            metrics.height = ascent - descent + gap;
        };
        if let Ok(hhea) = tables.hhea() {
            metrics.max_advance = hhea.advance_width_max().to_u16().into();
            set_lines(
                &mut metrics,
                hhea.ascender().to_i16().into(),
                hhea.descender().to_i16().into(),
                hhea.line_gap().to_i16().into(),
            );
        }
        if let Some(os2) = os2 {
            const USE_TYPOGRAPHIC: u16 = 1 << 7;
            let typographic = [
                os2.s_typo_ascender(),
                os2.s_typo_descender(),
                os2.s_typo_line_gap(),
            ]
            .map(i32::from);
            let is_empty = metrics.ascent == 0 && metrics.descent == 0;
            if os2.fs_selection().bits() & USE_TYPOGRAPHIC != 0
                || is_empty && (typographic[0] != 0 || typographic[1] != 0)
            {
                let [ascent, descent, gap] = typographic;
                set_lines(&mut metrics, ascent, descent, gap);
            } else if is_empty {
                let (ascent, descent) = (os2.us_win_ascent().into(), os2.us_win_descent());
                set_lines(&mut metrics, ascent, -i32::from(descent), 0);
            }
        }
        let (mut position, mut thickness) = (0, 0);
        if let Ok(post) = tables.post() {
            position = post.underline_position().to_i16().into();
            thickness = post.underline_thickness().to_i16().into();
        }
        let coordinates = self.font.normalized_coords();
        if let Some(mvar) = tables.mvar().ok().filter(|_| !coordinates.is_empty()) {
            let delta = |tag| {
                let delta = mvar.metric_delta(Tag::new(tag), coordinates);
                delta.map_or(0, |delta| delta.to_i32())
            };
            let gap = metrics.height - metrics.ascent + metrics.descent + delta(b"hlgp");
            let ascent = metrics.ascent + delta(b"hasc");
            let descent = metrics.descent + delta(b"hdsc");
            set_lines(&mut metrics, ascent, descent, gap);
            position += delta(b"undo");
            thickness += delta(b"unds");
        }
        metrics.underline_position = position - thickness / 2;
        metrics.underline_thickness = thickness;
        metrics
    }

    fn strikes(&self) -> impl Iterator<Item = Strike<'_>> {
        let strikes = self.font.bitmap_strikes().iter();
        strikes.filter(|strike| strike.ppem_x() > 0 && strike.ppem_y() > 0)
    }

    /// The size of the pictures to use for text of this size, in pixels: the nearest that is
    /// larger, or the largest.
    pub fn best_strike(&self, size: f64) -> Option<u16> {
        let mut best: Option<(f64, u16)> = None;
        for strike in self.strikes() {
            let distance = f64::from(strike.ppem_y()) - size;
            let is_better = best.is_none_or(|(best, _)| {
                best < 0.0 && distance >= best || distance.abs() <= best
            });
            if is_better {
                best = Some((distance, strike.ppem_y()));
            }
        }
        best.map(|(_, size)| size)
    }

    pub fn strike_metrics(&self, size: u16) -> Option<StrikeMetrics> {
        let index = self
            .font
            .bitmap_strikes()
            .iter()
            .position(|strike| strike.ppem_y() == size && strike.ppem_x() > 0)?;
        let tables = self.font.tables();
        let sizes = if let Ok(cblc) = tables.cblc() {
            cblc.bitmap_sizes()
        } else if let Ok(eblc) = tables.eblc() {
            eblc.bitmap_sizes()
        } else {
            let scale = self.scale(i32::from(size) * 64);
            let lines = self.line_metrics();
            return Some(StrikeMetrics {
                ascent: fixed::mul(lines.ascent, scale),
                descent: fixed::mul(lines.descent, scale),
                height: fixed::mul(lines.height, scale),
                max_advance: fixed::mul(lines.max_advance, scale),
            });
        };
        let strike = sizes.get(index)?;
        let hori = strike.hori();
        let pixels = |value: i8| i32::from(value) * 64;
        let (mut ascent, mut descent) = (pixels(hori.ascender()), pixels(hori.descender()));
        let (highest, lowest) = (
            pixels(hori.max_before_bl()),
            pixels(hori.min_after_bl()),
        );
        // Many fonts have nothing or the wrong sign here.
        if descent > 0 {
            if lowest < 0 {
                descent = -descent;
            }
        } else if descent == 0 && ascent == 0 {
            (ascent, descent) = if highest != 0 || lowest != 0 {
                (highest, lowest)
            } else {
                (i32::from(size) * 64, 0)
            };
        }
        let mut height = ascent - descent;
        if height == 0 {
            height = i32::from(size) * 64;
            descent = ascent - height;
        }
        let max_advance = i32::from(hori.min_origin_sb())
            + i32::from(hori.width_max())
            + i32::from(hori.min_advance_sb());
        Some(StrikeMetrics {
            ascent,
            descent,
            height,
            max_advance: max_advance * 64,
        })
    }

    fn scaler(&self, key: ScalerKey) -> Arc<ScalerFont> {
        let mut scalers = self.scalers.lock();
        if let Some(index) = scalers.iter().rposition(|(other, _)| *other == key) {
            scalers[index..].rotate_left(1);
            return scalers[scalers.len() - 1].1.clone();
        }
        let scaler = Arc::new(self.new_scaler(key));
        if scalers.len() == Self::MOST_SCALERS {
            scalers.remove(0);
        }
        scalers.push((key, scaler.clone()));
        scaler
    }

    fn new_scaler(&self, key: ScalerKey) -> ScalerFont {
        let size = key.size as f32 / 64.0;
        let target = match key.hinting {
            Hinting::None => return ScalerFont::unhinted(self.font.clone(), Some(size)),
            Hinting::Light => RasterTarget::Light,
            Hinting::Normal => RasterTarget::Normal,
            Hinting::Lcd => RasterTarget::Lcd,
            Hinting::VerticalLcd => RasterTarget::VerticalLcd,
            Hinting::Mono => RasterTarget::Mono,
        };
        let is_true_type = self.font.tables().glyf().is_ok();
        let options = match key.hinter {
            Hinter::Font => HintOptions::interpreter(),
            Hinter::Automatic => HintOptions::auto(),
            // The instructions in fonts of the other kind only move points up and down anyway.
            Hinter::Best if key.hinting == Hinting::Light && is_true_type => HintOptions::auto(),
            Hinter::Best => HintOptions::auto_fallback(),
        };
        let options = options.with_target(target).with_classic_cleartype(true);
        ScalerFont::hinted(self.font.clone(), size, options)
    }

    fn bitmap(&self, glyph: GlyphId, size: Size) -> Option<BitmapGlyph<'_>> {
        let pixels = |size: i32| (size + 32) >> 6;
        self.strikes()
            .find(|strike| {
                i32::from(strike.ppem_x()) == pixels(size.x)
                    && i32::from(strike.ppem_y()) == pixels(size.y)
            })?
            .get(glyph)
    }

    fn bitmap_advance(&self, glyph: &BitmapGlyph) -> i32 {
        let pixels = glyph.h_advance().unwrap_or_else(|| {
            let advance = self.linear_advance(glyph.glyph());
            let units_per_em = u32::from(self.font.units_per_em()).max(1);
            advance as u32 * u32::from(glyph.ppem_x()) / units_per_em
        });
        pixels as i32 * 64
    }

    /// In units of the font.
    fn linear_advance(&self, glyph: GlyphId) -> i32 {
        let advance = self.font.glyph_metrics().h_advance_exact(glyph);
        advance.round().to_i32().max(0)
    }

    /// The size of a picture, and how far to go to the next glyph, without decoding it.
    pub fn bitmap_placement(&self, glyph: u32, size: Size) -> Option<(Bounds, i32)> {
        let glyph = self.bitmap(GlyphId::new(glyph), size)?;
        let placement = bitmap::Placement::of(&glyph);
        let bounds = Bounds {
            x_min: placement.left * 64,
            y_min: (placement.top - placement.height as i32) * 64,
            x_max: (placement.left + placement.width as i32) * 64,
            y_max: placement.top * 64,
        };
        Some((bounds, self.bitmap_advance(&glyph)))
    }

    /// The advance of what [`Face::load`] returns, mostly without loading the glyph.
    pub fn advance(&self, glyph: u32, options: &Options) -> Option<i32> {
        let Size { x, y } = options.size;
        let is_linear = match options.hinting {
            Hinting::None | Hinting::Light => x == y && self.is_scalable,
            _ => false,
        };
        if !is_linear || glyph >= self.font.num_glyphs() || y <= 0 {
            return self.load(glyph, options).map(|glyph| glyph.advance());
        }
        if options.bitmaps
            && let Some((_, advance)) = self.bitmap_placement(glyph, options.size)
        {
            return Some(advance);
        }
        let advance = fixed::mul(self.linear_advance(GlyphId::new(glyph)), self.scale(y));
        Some(match options.hinting {
            Hinting::None => advance,
            _ => (advance + 32) & !63,
        })
    }

    /// Returns None if the font does not have this glyph, or if it is damaged.
    pub fn load(&self, glyph: u32, options: &Options) -> Option<Glyph> {
        let Size { x, y } = options.size;
        if glyph >= self.font.num_glyphs() || x <= 0 || y <= 0 {
            return None;
        }
        let glyph = GlyphId::new(glyph);
        if options.bitmaps
            && let Some(glyph) = self.bitmap(glyph, options.size)
            && let Some(bitmap) = Bitmap::read(&glyph)
        {
            return Some(Glyph::Bitmap {
                bitmap,
                advance: self.bitmap_advance(&glyph),
                size: glyph.ppem_y(),
            });
        }
        if !self.is_scalable {
            // Such fonts have no pictures of spaces.
            self.font.tables().hmtx().ok()?;
            return Some(Glyph::Outline {
                outline: Outline::default(),
                advance: fixed::mul(self.linear_advance(glyph), self.scale(x)),
            });
        }

        let scaler = self.scaler(ScalerKey {
            size: y,
            hinting: options.hinting,
            hinter: options.hinter,
        });
        let mut collector = outline::Collector::default();
        let mut advance = None;
        if let Some(outline) = scaler.outline(glyph) {
            let metrics = outline.draw(DrawMemory::Scratch, &mut collector).ok()?;
            collector.outline.has_overlaps = metrics.has_overlaps;
            advance = metrics.h_advance;
        }
        let mut advance = match advance {
            Some(advance) => (advance * 64.0).round() as i32,
            None => {
                let advance = fixed::mul(self.linear_advance(glyph), self.scale(y));
                match options.hinting {
                    Hinting::None => advance,
                    _ => (advance + 32) & !63,
                }
            }
        };
        let mut outline = collector.outline;
        if x != y {
            let factor = fixed::div(x, y);
            outline.stretch(factor);
            advance = fixed::mul(advance, factor);
        }
        Some(Glyph::Outline { outline, advance })
    }

    /// How much bolder glyphs of this size get if the font has no bold ones.
    pub fn bold_strength(&self, size: i32) -> i32 {
        fixed::mul(self.font.units_per_em().into(), self.scale(size)) / 48
    }
}

impl Glyph {
    pub fn advance(&self) -> i32 {
        match self {
            Glyph::Outline { advance, .. } | Glyph::Bitmap { advance, .. } => *advance,
        }
    }

    /// `strength` is that of [`Face::bold_strength`].
    pub fn embolden(&mut self, strength: i32) {
        match self {
            Glyph::Outline { outline, advance } => {
                outline.embolden(strength);
                *advance += strength;
            }
            Glyph::Bitmap {
                bitmap, advance, ..
            } => {
                let strength = bitmap_bold_strength(strength);
                bitmap.embolden((strength / 64) as usize);
                *advance += strength;
            }
        }
    }
}

/// Pictures can only get wider by whole pixels, and get twice as bold.
pub fn bitmap_bold_strength(strength: i32) -> i32 {
    ((2 * strength) & !63).max(64)
}

/// Which pixels to make for an outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// One byte for each pixel.
    Gray,
    /// One byte for each pixel, which is 0 or 255.
    Mono,
    /// Three bytes for each pixel, for the red, green and blue part, which are next to each other
    /// on the screen.
    Lcd(LcdFilter),
    /// The same if they are above each other.
    VerticalLcd(LcdFilter),
}

/// Makes the colored edges of text for such screens less visible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LcdFilter {
    None,
    #[default]
    Default,
    Light,
}

impl LcdFilter {
    fn weights(self) -> Option<[u32; 5]> {
        match self {
            LcdFilter::None => None,
            LcdFilter::Default => Some([0x08, 0x4d, 0x56, 0x4d, 0x08]),
            LcdFilter::Light => Some([0x00, 0x55, 0x56, 0x55, 0x00]),
        }
    }
}

/// Draws an outline into so many pixels, in rows from the top down. The outline must fit in there,
/// with its origin at the bottom left.
pub fn rasterize(outline: &Outline, width: usize, height: usize, mode: Mode) -> Vec<u8> {
    match mode {
        Mode::Gray if outline.has_overlaps => {
            raster::coverage_with_overlaps(outline, width, height)
        }
        Mode::Gray => raster::coverage(outline, width, height),
        Mode::Mono => {
            let mut pixels = raster::coverage(outline, width, height);
            for pixel in &mut pixels {
                *pixel = if *pixel >= 128 { 255 } else { 0 };
            }
            pixels
        }
        Mode::Lcd(filter) => {
            let mut wide = outline.clone();
            wide.points.iter_mut().for_each(|(x, _)| *x *= 3);
            let mut pixels = raster::coverage(&wide, 3 * width, height);
            if let Some(weights) = filter.weights().filter(|_| width > 0) {
                for row in pixels.chunks_exact_mut(3 * width) {
                    raster::filter(row, 1, weights);
                }
            }
            pixels
        }
        Mode::VerticalLcd(filter) => {
            let mut tall = outline.clone();
            tall.points.iter_mut().for_each(|(_, y)| *y *= 3);
            let mut rows = raster::coverage(&tall, width, 3 * height);
            if let Some(weights) = filter.weights() {
                for x in 0..width.min(rows.len()) {
                    raster::filter(&mut rows[x..], width, weights);
                }
            }
            let mut pixels = Vec::with_capacity(rows.len());
            for y in 0..height {
                for x in 0..width {
                    pixels.extend((0..3).map(|part| rows[(3 * y + part) * width + x]));
                }
            }
            pixels
        }
    }
}
