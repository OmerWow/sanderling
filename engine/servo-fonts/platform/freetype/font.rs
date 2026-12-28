/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::fs::File;
use std::sync::Arc;

use app_units::Au;
use euclid::default::{Point2D, Rect, Size2D};
use font_glyphs::{Face, Glyph, Hinter, Hinting, Options, Size, StrikeMetrics};
use fonts_traits::{
    FontDataAndIndex, FontIdentifier, LocalFontIdentifier, SkrifaFont, local_fonts,
};
use log::debug;
use memmap2::Mmap;
use read_fonts::TableProvider;
use read_fonts::types::Tag;
use skrifa::font::Blob;
use style::Zero;
use webrender_api::{FontHinting, FontInstanceFlags, FontInstancePlatformOptions, FontVariation};

use crate::FontData;
use crate::font::{FontMetrics, FontTableMethods, FractionalPixel, PlatformFontMethods};
use crate::glyph::GlyphId;

/// The fallback hinting style to use when there is no user-specified default
/// hinting style.
///
/// This defaults to slight hinting, which is what most Linux distros use by
/// default, and is a better default than no hinting. Embedded devices such as
/// Android and OHOS typically have high density screens.
const FALLBACK_HINTING: (FontHinting, Hinting) =
    if cfg!(any(target_os = "android", target_env = "ohos")) {
        (FontHinting::None, Hinting::None)
    } else {
        (FontHinting::Light, Hinting::Light)
    };

/// Convert 26.6 fixed point to an [`f64`].
fn fixed_26_dot_6_to_float(fixed: i32) -> f64 {
    fixed as f64 / 64.0
}

#[derive(Debug)]
pub struct FontTable {
    data: FontDataAndIndex,
    tag: Tag,
}

impl FontTableMethods for FontTable {
    fn buffer(&self) -> &[u8] {
        let font_ref = self.data.font_ref().expect("Font checked before creating");
        let table_data = font_ref
            .table_data(self.tag)
            .expect("Table existence checked before creating");
        table_data.as_bytes()
    }
}

#[derive(Debug)]
pub struct PlatformFont {
    face: Face,
    requested_face_size: Au,
    /// The size of the pictures in a font that has nothing else, and otherwise the same.
    actual_face_size: Au,
    variations: Vec<FontVariation>,
    synthetic_bold: bool,
    /// A member that allows using `skrifa` to read values from this font.
    /// Eventually, this should be eliminated in favor of reading the shared
    /// `SkrifaFont` from the `Font` itself.
    data_and_index: FontDataAndIndex,
}

impl PlatformFontMethods for PlatformFont {
    fn new_from_data(
        _font_identifier: FontIdentifier,
        font_data: &FontData,
        requested_size: Option<Au>,
    ) -> Result<PlatformFont, &'static str> {
        Self::new(font_data.clone(), 0, 0, requested_size)
    }

    fn new_from_local_font_identifier(
        font_identifier: LocalFontIdentifier,
        requested_size: Option<Au>,
    ) -> Result<PlatformFont, &'static str> {
        // Sanderling: a process that cannot open files gets the font from the browser.
        let data = if let Some(data) = local_fonts::get(&font_identifier) {
            data.ok_or("The browser does not have this font")?.font.data
        } else {
            let Ok(memory_mapped_font_data) = File::open(&*font_identifier.path)
                .and_then(|file| unsafe { Mmap::map(&file) })
                .map(Arc::new)
            else {
                return Err("Could not memory map font");
            };
            FontData::MemoryMapped(memory_mapped_font_data)
        };
        Self::new(
            data,
            font_identifier.index(),
            font_identifier.face_index_for_freetype(),
            requested_size,
        )
    }

    fn create_skrifa_font(&self) -> Option<Arc<SkrifaFont>> {
        SkrifaFont::new(
            Blob::Shared(Arc::new(self.data_and_index.data.clone())),
            self.data_and_index.index,
        )
    }

    fn copy_with_variations(mut self, variations: &[FontVariation]) -> Result<Self, &'static str> {
        if variations.is_empty() || !servo_config::pref!(layout_css_font_variations_enabled) {
            return Ok(self);
        }

        // Only what the font has counts, within its range.
        self.variations = self
            .face
            .font()
            .axes()
            .iter()
            .filter_map(|axis| {
                let tag = u32::from_be_bytes(axis.tag().to_be_bytes());
                let variation = variations.iter().find(|variation| variation.tag == tag)?;
                Some(FontVariation {
                    tag,
                    value: variation
                        .value
                        .min(axis.max_value())
                        .max(axis.min_value()),
                })
            })
            .collect();
        if !self.face.font().axes().is_empty() {
            self.face = self.face.with_variations(
                self.variations
                    .iter()
                    .map(|variation| (Tag::from_be_bytes(variation.tag.to_be_bytes()), variation.value)),
            );
        }
        Ok(self)
    }

    fn copy_with_synthetic_bold(mut self) -> Result<Self, &'static str> {
        self.synthetic_bold = true;
        Ok(self)
    }

    fn glyph_index(&self, codepoint: char) -> Option<GlyphId> {
        let index = self.face.glyph_index(codepoint).filter(|index| *index != 0);
        if index.is_none() {
            debug!(
                "Invalid codepoint: U+{:04X} ('{}')",
                codepoint as u32, codepoint
            );
        }
        index
    }

    fn glyph_h_advance(&self, glyph: GlyphId) -> Option<FractionalPixel> {
        let options = self.options(FALLBACK_HINTING.1);
        let Some(mut advance) = self.face.advance(glyph, &options) else {
            debug!("Unable to load glyph {glyph}");
            return None;
        };
        if self.synthetic_bold {
            let strength = self.face.bold_strength(options.size.y);
            let is_bitmap = self.face.bitmap_placement(glyph, options.size).is_some();
            advance += if is_bitmap {
                font_glyphs::bitmap_bold_strength(strength)
            } else {
                strength
            };
        }
        Some(fixed_26_dot_6_to_float(advance) * self.unscalable_font_metrics_scale())
    }

    fn metrics(&self) -> FontMetrics {
        let face = &self.face;
        let font_ref = self.data_and_index.font_ref();
        let line_metrics = face.line_metrics();

        let mut max_advance;
        let mut max_ascent;
        let mut max_descent;
        let mut line_height;
        let mut y_scale = 0.0;
        let mut em_height;
        if face.is_scalable() {
            // The scale turns design units into units of 1/64 pixels, and is in 16.16 fixed point
            // format. This converts the value to a float without losing precision.
            y_scale = face.scale(self.size().y) as f64 / 65536.0 / 64.0;

            max_advance = line_metrics.max_advance as f64 * y_scale;
            max_ascent = line_metrics.ascent as f64 * y_scale;
            max_descent = -line_metrics.descent as f64 * y_scale;
            line_height = line_metrics.height as f64 * y_scale;
            em_height = line_metrics.units_per_em as f64 * y_scale;
        } else {
            let strike_size = self.actual_face_size.to_f64_px();
            let StrikeMetrics {
                ascent,
                descent,
                height,
                max_advance: strike_max_advance,
            } = face.strike_metrics(strike_size as u16).unwrap_or_default();
            max_advance = fixed_26_dot_6_to_float(strike_max_advance);
            max_ascent = fixed_26_dot_6_to_float(ascent);
            max_descent = -fixed_26_dot_6_to_float(descent);
            line_height = fixed_26_dot_6_to_float(height);

            em_height = strike_size;
            if let Ok(head) = font_ref.clone().and_then(|font_ref| font_ref.head()) {
                // Bug 1267909 - Even if the font is not explicitly scalable, if the face has color
                // bitmaps, it should be treated as scalable and scaled to the desired size. Metrics
                // based on y_ppem need to be rescaled for the adjusted size.
                if face.has_color() {
                    em_height = self.requested_face_size.to_f64_px();
                    let adjust_scale = em_height / strike_size;
                    max_advance *= adjust_scale;
                    max_descent *= adjust_scale;
                    max_ascent *= adjust_scale;
                    line_height *= adjust_scale;
                }
                y_scale = em_height / head.units_per_em() as f64;
            }
        }

        // 'leading' is supposed to be the vertical distance between two baselines,
        // reflected by the height of a line. On OS X (w/ CTFont),
        // leading represents the distance between the bottom of a line descent to
        // the top of the next line's ascent or: (line_height - ascent - descent),
        // see http://stackoverflow.com/a/5635981 for CTFont implementation.
        // Convert using a formula similar to what CTFont returns for consistency.
        let leading = line_height - (max_ascent + max_descent);

        let underline_size = line_metrics.underline_thickness as f64 * y_scale;
        let underline_offset = line_metrics.underline_position as f64 * y_scale + 0.5;

        // The default values for strikeout size and offset. Use OpenType spec's suggested position
        // for Roman font as the default for offset.
        let mut strikeout_size = underline_size;
        let mut strikeout_offset = em_height * 409.0 / 2048.0 + 0.5 * strikeout_size;

        // CSS 2.1, section 4.3.2 Lengths: "In the cases where it is
        // impossible or impractical to determine the x-height, a value of
        // 0.5em should be used."
        let mut x_height = 0.5 * em_height;
        let mut average_advance = 0.0;

        if let Ok(os2) = font_ref.and_then(|font_ref| font_ref.os2()) {
            let y_strikeout_size = os2.y_strikeout_size();
            let y_strikeout_position = os2.y_strikeout_position();
            if !y_strikeout_size.is_zero() && !y_strikeout_position.is_zero() {
                strikeout_size = y_strikeout_size as f64 * y_scale;
                strikeout_offset = y_strikeout_position as f64 * y_scale;
            }

            let sx_height = os2.sx_height().unwrap_or(0);
            if !sx_height.is_zero() {
                x_height = sx_height as f64 * y_scale;
            }

            let x_average_char_width = os2.x_avg_char_width();
            if !x_average_char_width.is_zero() {
                average_advance = x_average_char_width as f64 * y_scale;
            }
        }

        if average_advance.is_zero() {
            average_advance = self
                .glyph_index('0')
                .and_then(|idx| self.glyph_h_advance(idx))
                .unwrap_or(max_advance);
        }

        let zero_horizontal_advance = self
            .glyph_index('0')
            .and_then(|idx| self.glyph_h_advance(idx))
            .map(Au::from_f64_px);
        let ic_horizontal_advance = self
            .glyph_index('\u{6C34}')
            .and_then(|idx| self.glyph_h_advance(idx))
            .map(Au::from_f64_px);
        let space_advance = self
            .glyph_index(' ')
            .and_then(|idx| self.glyph_h_advance(idx))
            .unwrap_or(average_advance);

        FontMetrics {
            underline_size: Au::from_f64_px(underline_size),
            underline_offset: Au::from_f64_px(underline_offset),
            strikeout_size: Au::from_f64_px(strikeout_size),
            strikeout_offset: Au::from_f64_px(strikeout_offset),
            leading: Au::from_f64_px(leading),
            x_height: Au::from_f64_px(x_height),
            em_size: Au::from_f64_px(em_height),
            ascent: Au::from_f64_px(max_ascent),
            descent: Au::from_f64_px(max_descent),
            max_advance: Au::from_f64_px(max_advance),
            average_advance: Au::from_f64_px(average_advance),
            line_gap: Au::from_f64_px(line_height),
            zero_horizontal_advance,
            ic_horizontal_advance,
            space_advance: Au::from_f64_px(space_advance),
            square_glyph: None,
        }
    }

    fn table_for_tag(&self, tag: Tag) -> Option<FontTable> {
        let font_ref = self.data_and_index.font_ref().ok()?;
        let _table_data = font_ref.table_data(tag)?;
        Some(FontTable {
            data: self.data_and_index.clone(),
            tag,
        })
    }

    fn typographic_bounds(&self, glyph_id: GlyphId) -> Rect<f32> {
        let options = self.options(Hinting::None);
        let (bounds, scale) =
            if let Some((bounds, _)) = self.face.bitmap_placement(glyph_id, options.size) {
                (bounds, self.unscalable_font_metrics_scale())
            } else if let Some(Glyph::Outline { outline, .. }) = self.face.load(glyph_id, &options) {
                (outline.bounds(), 1.0)
            } else {
                debug!("Unable to load glyph {glyph_id}");
                return Rect::default();
            };
        Rect::new(
            Point2D::new(bounds.x_min as f32, bounds.y_min as f32),
            Size2D::new(
                (bounds.x_max - bounds.x_min) as f32,
                (bounds.y_max - bounds.y_min) as f32,
            ),
        ) * (scale as f32 / 64.)
    }

    fn webrender_font_instance_flags(&self) -> FontInstanceFlags {
        // On other platforms, we only pass this when we know that we are loading a font with
        // color characters, but not passing this flag simply *prevents* WebRender from
        // loading bitmaps. There's no harm to always passing it.
        let mut flags = FontInstanceFlags::EMBEDDED_BITMAPS;

        // TODO: Add support for synthetic italics.
        // <https://github.com/servo/servo/issues/39637>
        if self.synthetic_bold {
            flags |= FontInstanceFlags::SYNTHETIC_BOLD;
        }

        flags
    }

    fn webrender_font_instance_platform_options(&self) -> FontInstancePlatformOptions {
        FontInstancePlatformOptions {
            // TODO: We should eventually read the hinting style from the system when
            // possible such as from Fontconfig.
            hinting: FALLBACK_HINTING.0,
            ..Default::default()
        }
    }

    fn variations(&self) -> &[FontVariation] {
        &self.variations
    }
}

impl PlatformFont {
    /// `index` is the place of the font in a collection, and `face_index` also says which of its
    /// named instances to use.
    fn new(
        data: FontData,
        index: u32,
        face_index: u32,
        requested_size: Option<Au>,
    ) -> Result<Self, &'static str> {
        let face =
            Face::new(Arc::new(data.clone()), face_index).ok_or("Could not read the font")?;
        let actual_size = match requested_size {
            Some(requested_size) if !face.is_scalable() => {
                let strike = face.best_strike(requested_size.to_f64_px());
                Au::from_f64_px(strike.ok_or("No fixed sizes available")?.into())
            },
            _ => requested_size.unwrap_or_default(),
        };
        Ok(Self {
            face,
            requested_face_size: requested_size.unwrap_or_default(),
            actual_face_size: actual_size,
            variations: vec![],
            synthetic_bold: false,
            data_and_index: FontDataAndIndex { data, index },
        })
    }

    fn size(&self) -> Size {
        let pixels = self.actual_face_size.to_f64_px();
        Size::from_pixels(pixels, pixels)
    }

    fn options(&self, hinting: Hinting) -> Options {
        Options {
            size: self.size(),
            hinting,
            hinter: Hinter::Best,
            bitmaps: true,
        }
    }

    /// Find the scale to use for metrics of unscalable fonts. Unscalable fonts, those using bitmap
    /// glyphs, are scaled after glyph rasterization. In order for metrics to match the final scaled
    /// font, we need to scale them based on the final size and the actual font size.
    fn unscalable_font_metrics_scale(&self) -> f64 {
        self.requested_face_size.to_f64_px() / self.actual_face_size.to_f64_px()
    }
}
