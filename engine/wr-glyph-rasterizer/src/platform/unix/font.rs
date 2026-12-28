/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

use api::{ColorU, GlyphDimensions, FontKey, FontRenderMode};
use api::{FontInstancePlatformOptions, FontLCDFilter, FontHinting};
use api::{FontInstanceFlags, FontTemplate, FontVariation, NativeFontHandle};
use crate::gamma_lut::{ColorLut, GammaLut};
use crate::rasterizer::{FontInstance, GlyphFormat, GlyphKey};
use crate::rasterizer::{GlyphRasterError, GlyphRasterResult, RasterizedGlyph};
use crate::types::FastHashMap;
use font_glyphs::{BitmapPixels, Bounds, Face, Glyph, Hinter, Hinting, LcdFilter, Mode};
use font_glyphs::{Options, Outline, Size, Transform};
use memmap2::Mmap;
use skrifa::raw::types::Tag;
use std::cmp::max;
use std::fs::File;
use std::mem;
use std::sync::{Arc, Mutex};

struct CachedFont {
    template: FontTemplate,
    /// The font with the default values of its axes.
    face: Arc<Face>,
    /// The same with other values, the last used at the end.
    variations: Mutex<Vec<(Vec<FontVariation>, Arc<Face>)>>,
}

impl CachedFont {
    const MOST_VARIATIONS: usize = 8;

    fn new(template: FontTemplate) -> Option<Self> {
        let face = match template {
            FontTemplate::Raw(ref bytes, index) => Face::new(bytes.clone(), index)?,
            FontTemplate::Native(NativeFontHandle { ref path, index }) => {
                let file = File::open(path).ok()?;
                // SAFETY: Font files are replaced, not changed, when they are updated.
                let data = unsafe { Mmap::map(&file).ok()? };
                Face::new(Arc::new(data), index)?
            }
        };
        Some(CachedFont {
            template,
            face: Arc::new(face),
            variations: Mutex::default(),
        })
    }

    fn face(&self, variations: &[FontVariation]) -> Arc<Face> {
        if variations.is_empty() || self.face.font().axes().is_empty() {
            return self.face.clone();
        }
        let mut cached = self.variations.lock().unwrap();
        if let Some(index) = cached.iter().rposition(|(other, _)| other == variations) {
            cached[index ..].rotate_left(1);
            return cached[cached.len() - 1].1.clone();
        }
        let face = Arc::new(self.face.with_variations(variations.iter().map(|variation| {
            (Tag::from_be_bytes(variation.tag.to_be_bytes()), variation.value)
        })));
        if cached.len() == Self::MOST_VARIATIONS {
            cached.remove(0);
        }
        cached.push((variations.to_vec(), face.clone()));
        face
    }
}

lazy_static! {
    // Maps a template to a cached font that may be used across all threads.
    static ref FONT_CACHE: Mutex<FastHashMap<FontTemplate, Arc<CachedFont>>> = Mutex::default();
}

fn cached_font(template: FontTemplate) -> Option<Arc<CachedFont>> {
    let mut cache = FONT_CACHE.lock().unwrap();
    if let Some(font) = cache.get(&template) {
        return Some(font.clone());
    }
    let font = Arc::new(CachedFont::new(template.clone())?);
    cache.insert(template, font.clone());
    Some(font)
}

pub struct FontContext {
    fonts: FastHashMap<FontKey, Arc<CachedFont>>,
    gamma_luts: FastHashMap<(i16, i16), GammaLut>,
}

fn get_skew_bounds(bottom: i32, top: i32, skew_factor: f32, _vertical: bool) -> (f32, f32) {
    let skew_min = (bottom as f32 + 0.5) * skew_factor;
    let skew_max = (top as f32 - 0.5) * skew_factor;
    // Negative skew factor may switch the sense of skew_min and skew_max.
    (skew_min.min(skew_max).floor(), skew_min.max(skew_max).ceil())
}

fn skew_bitmap(
    bitmap: &[u8],
    width: usize,
    height: usize,
    left: i32,
    top: i32,
    skew_factor: f32,
    vertical: bool, // TODO: vertical skew not yet implemented!
) -> (Vec<u8>, usize, i32) {
    let stride = width * 4;
    // Calculate the skewed horizontal offsets of the bottom and top of the glyph.
    let (skew_min, skew_max) = get_skew_bounds(top - height as i32, top, skew_factor, vertical);
    // Allocate enough extra width for the min/max skew offsets.
    let skew_width = width + (skew_max - skew_min) as usize;
    let mut skew_buffer = vec![0u8; skew_width * height * 4];
    for y in 0 .. height {
        // Calculate a skew offset at the vertical center of the current row.
        let offset = (top as f32 - y as f32 - 0.5) * skew_factor - skew_min;
        // Get a blend factor in 0..256 constant across all pixels in the row.
        let blend = (offset.fract() * 256.0) as u32;
        let src_row = y * stride;
        let dest_row = (y * skew_width + offset.floor() as usize) * 4;
        let mut prev_px = [0u32; 4];
        for (src, dest) in
            bitmap[src_row .. src_row + stride].chunks(4).zip(
                skew_buffer[dest_row .. dest_row + stride].chunks_mut(4)
            ) {
            let px = [src[0] as u32, src[1] as u32, src[2] as u32, src[3] as u32];
            // Blend current pixel with previous pixel based on blend factor.
            let next_px = [px[0] * blend, px[1] * blend, px[2] * blend, px[3] * blend];
            dest[0] = ((((px[0] << 8) - next_px[0]) + prev_px[0] + 128) >> 8) as u8;
            dest[1] = ((((px[1] << 8) - next_px[1]) + prev_px[1] + 128) >> 8) as u8;
            dest[2] = ((((px[2] << 8) - next_px[2]) + prev_px[2] + 128) >> 8) as u8;
            dest[3] = ((((px[3] << 8) - next_px[3]) + prev_px[3] + 128) >> 8) as u8;
            // Save the remainder for blending onto the next pixel.
            prev_px = next_px;
        }
        // If the skew misaligns the final pixel, write out the remainder.
        if blend > 0 {
            let dest = &mut skew_buffer[dest_row + stride .. dest_row + stride + 4];
            dest[0] = ((prev_px[0] + 128) >> 8) as u8;
            dest[1] = ((prev_px[1] + 128) >> 8) as u8;
            dest[2] = ((prev_px[2] + 128) >> 8) as u8;
            dest[3] = ((prev_px[3] + 128) >> 8) as u8;
        }
    }
    (skew_buffer, skew_width, left + skew_min as i32)
}

fn transpose_bitmap(bitmap: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut transposed = vec![0u8; width * height * 4];
    for (y, row) in bitmap.chunks(width * 4).enumerate() {
        let mut offset = y * 4;
        for src in row.chunks(4) {
            transposed[offset .. offset + 4].copy_from_slice(src);
            offset += height * 4;
        }
    }
    transposed
}

fn flip_bitmap_x(bitmap: &mut [u8], width: usize) {
    for row in bitmap.chunks_exact_mut(width * 4) {
        row.as_chunks_mut::<4>().0.reverse();
    }
}

fn flip_bitmap_y(bitmap: &mut [u8], width: usize, height: usize) {
    let (upper, lower) = bitmap.split_at_mut(height / 2 * width * 4);
    let upper = upper.chunks_exact_mut(width * 4);
    for (upper, lower) in upper.zip(lower.chunks_exact_mut(width * 4).rev()) {
        upper.swap_with_slice(lower);
    }
}

impl FontContext {
    pub fn distribute_across_threads() -> bool {
        false
    }

    pub fn new() -> FontContext {
        FontContext {
            fonts: FastHashMap::default(),
            gamma_luts: FastHashMap::default(),
        }
    }

    pub fn add_raw_font(&mut self, font_key: &FontKey, bytes: Arc<Vec<u8>>, index: u32) {
        if !self.fonts.contains_key(font_key) {
            let len = bytes.len();
            match cached_font(FontTemplate::Raw(bytes, index)) {
                Some(font) => self.fonts.insert(*font_key, font),
                None => panic!("adding raw font failed: {} bytes", len),
            };
        }
    }

    pub fn add_native_font(&mut self, font_key: &FontKey, native_font_handle: NativeFontHandle) {
        if !self.fonts.contains_key(font_key) {
            let path = native_font_handle.path.to_string_lossy().into_owned();
            match cached_font(FontTemplate::Native(native_font_handle)) {
                Some(font) => self.fonts.insert(*font_key, font),
                None => panic!("adding native font failed: file={}", path),
            };
        }
    }

    /// Returns whether the font described by `template` actually contains
    /// embedded bitmap strikes. The
    /// `EMBEDDED_BITMAPS` instance flag is unreliable here because on unix it
    /// only reflects a fontconfig preference and is set even for ordinary
    /// outline fonts, so anything that needs to know whether a glyph will really
    /// rasterize to a bitmap must consult the face itself. The face is loaded
    /// into the shared cache that the rasterizing worker threads reuse, so this
    /// does not duplicate work.
    pub fn has_bitmap_strikes(template: &FontTemplate) -> bool {
        cached_font(template.clone()).map_or(false, |cached| cached.face.has_bitmaps())
    }

    pub fn delete_font(&mut self, font_key: &FontKey) {
        if let Some(cached) = self.fonts.remove(font_key) {
            // If the only references to this font are the FontCache and this FontContext,
            // then delete the font as there are no other existing users.
            if Arc::strong_count(&cached) <= 2 {
                FONT_CACHE.lock().unwrap().remove(&cached.template);
            }
        }
    }

    pub fn delete_font_instance(&mut self, _instance: &FontInstance) {
    }

    /// Returns the glyph and how much larger it has to be drawn.
    fn load_glyph(&self, font: &FontInstance, key: &GlyphKey) -> Option<(Glyph, f32)> {
        let face = self.fonts.get(&font.font_key)?.face(&font.variations);

        let FontInstancePlatformOptions { mut hinting, .. } = font.platform_options.unwrap_or_default();
        // Disable hinting if there is a non-axis-aligned transform.
        if font.synthetic_italics.is_enabled() ||
           ((font.transform.scale_x != 0.0 || font.transform.scale_y != 0.0) &&
            (font.transform.skew_x != 0.0 || font.transform.skew_y != 0.0)) {
            hinting = FontHinting::None;
        }
        let hinting = match (hinting, font.render_mode) {
            (FontHinting::None, _) => Hinting::None,
            (FontHinting::Mono, _) => Hinting::Mono,
            (FontHinting::Light, _) => Hinting::Light,
            (FontHinting::LCD, FontRenderMode::Subpixel) => {
                if font.flags.contains(FontInstanceFlags::LCD_VERTICAL) {
                    Hinting::VerticalLcd
                } else {
                    Hinting::Lcd
                }
            }
            _ => Hinting::Normal,
        };
        let hinter = if font.flags.contains(FontInstanceFlags::NO_AUTOHINT) {
            Hinter::Font
        } else if font.flags.contains(FontInstanceFlags::FORCE_AUTOHINT) {
            Hinter::Automatic
        } else {
            Hinter::Best
        };
        let bitmaps = font.flags.contains(FontInstanceFlags::EMBEDDED_BITMAPS);

        let (x_scale, y_scale) = font.transform.compute_scale().unwrap_or((1.0, 1.0));
        let req_size = font.size.to_f64_px();

        let (size, transform, scale) = if !face.is_scalable() {
            // Pictures are transformed after they are drawn.
            if !bitmaps {
                return None;
            }
            let strike = f64::from(face.best_strike(req_size * y_scale)?);
            (Size::from_pixels(strike, strike), Transform::IDENTITY, req_size / strike)
        } else {
            let mut shape = font.transform.invert_scale(x_scale, y_scale);
            if font.flags.contains(FontInstanceFlags::FLIP_X) {
                shape = shape.flip_x();
            }
            if font.flags.contains(FontInstanceFlags::FLIP_Y) {
                shape = shape.flip_y();
            }
            if font.flags.contains(FontInstanceFlags::TRANSPOSE) {
                shape = shape.swap_xy();
            }
            let (mut tx, mut ty) = (0.0, 0.0);
            if font.synthetic_italics.is_enabled() {
                let (shape_, (tx_, ty_)) = font.synthesize_italics(shape, y_scale * req_size);
                shape = shape_;
                tx = tx_;
                ty = ty_;
            };
            let transform = Transform {
                xx: (shape.scale_x * 65536.0) as i32,
                xy: (shape.skew_x * -65536.0) as i32,
                yx: (shape.skew_y * -65536.0) as i32,
                yy: (shape.scale_y * 65536.0) as i32,
                dx: (tx * 64.0) as i32,
                dy: (ty * -64.0) as i32,
            };
            (Size::from_pixels(req_size * x_scale, req_size * y_scale), transform, 1.0)
        };

        let options = Options { size, hinting, hinter, bitmaps };
        let mut glyph = match face.load(key.index(), &options) {
            Some(glyph) => glyph,
            None => {
                error!("Unable to load glyph");
                debug!("\t[{}] with {:?} from font {:?}", key.index(), options, font.font_key);
                return None;
            }
        };
        let scale = match glyph {
            Glyph::Outline { ref mut outline, .. } => {
                outline.transform(&transform);
                scale
            }
            Glyph::Bitmap { size, .. } => req_size / f64::from(size),
        };
        if font.flags.contains(FontInstanceFlags::SYNTHETIC_BOLD) {
            glyph.embolden(face.bold_strength(size.y));
        }
        Some((glyph, scale as f32))
    }

    // Get the bounding box for a glyph, accounting for sub-pixel positioning, and how far to move
    // its outline to draw it there.
    fn get_bounding_box(outline: &Outline, font: &FontInstance, glyph: &GlyphKey) -> (Bounds, (i32, i32)) {
        // Get the estimated bounding box (control points).
        let mut cbox = outline.bounds();

        // For spaces and other non-printable characters, early out.
        if outline.is_empty() {
            return (cbox, (0, 0));
        }

        // Apply extra pixel of padding for subpixel AA, due to the filter.
        if font.render_mode == FontRenderMode::Subpixel {
            let padding = 64;
            if font.flags.contains(FontInstanceFlags::LCD_VERTICAL) {
                cbox.y_min -= padding;
                cbox.y_max += padding;
            } else {
                cbox.x_min -= padding;
                cbox.x_max += padding;
            }
        }

        // Offset the bounding box by subpixel positioning.
        // Convert to 26.6 fixed point format.
        let (dx, dy) = font.get_subpx_offset(glyph);
        let (dx, dy) = ((dx * 64.0 + 0.5) as i32, -(dy * 64.0 + 0.5) as i32);

        // Outset the box to device pixel boundaries
        let cbox = Bounds {
            x_min: (cbox.x_min + dx) & !63,
            y_min: (cbox.y_min + dy) & !63,
            x_max: (cbox.x_max + dx + 63) & !63,
            y_max: (cbox.y_max + dy + 63) & !63,
        };
        (cbox, (dx - cbox.x_min, dy - cbox.y_min))
    }

    fn get_glyph_dimensions_impl(
        loaded: &Glyph,
        font: &FontInstance,
        glyph: &GlyphKey,
        scale: f32,
        use_transform: bool,
    ) -> GlyphDimensions {
        let (mut left, mut top, mut width, mut height) = match *loaded {
            Glyph::Bitmap { ref bitmap, .. } => {
                (bitmap.left, bitmap.top, bitmap.width as i32, bitmap.height as i32)
            }
            Glyph::Outline { ref outline, .. } => {
                let (cbox, _) = Self::get_bounding_box(outline, font, glyph);
                (
                    cbox.x_min >> 6,
                    cbox.y_max >> 6,
                    (cbox.x_max - cbox.x_min) >> 6,
                    (cbox.y_max - cbox.y_min) >> 6,
                )
            }
        };
        let mut advance = loaded.advance() as f32 / 64.0;
        if use_transform {
            if scale != 1.0 {
                let x0 = left as f32 * scale;
                let x1 = width as f32 * scale + x0;
                let y1 = top as f32 * scale;
                let y0 = y1 - height as f32 * scale;
                left = x0.round() as i32;
                top = y1.round() as i32;
                width = (x1.ceil() - x0.floor()) as i32;
                height = (y1.ceil() - y0.floor()) as i32;
                advance *= scale;
            }
            // An outline has already been transformed, so only handle bitmap glyphs.
            if let Glyph::Bitmap { .. } = loaded {
                if font.synthetic_italics.is_enabled() {
                    let (skew_min, skew_max) = get_skew_bounds(
                        top - height as i32,
                        top,
                        font.synthetic_italics.to_skew(),
                        font.flags.contains(FontInstanceFlags::VERTICAL),
                    );
                    left += skew_min as i32;
                    width += (skew_max - skew_min) as i32;
                }
                if font.flags.contains(FontInstanceFlags::TRANSPOSE) {
                    mem::swap(&mut width, &mut height);
                    mem::swap(&mut left, &mut top);
                    left -= width as i32;
                    top += height as i32;
                }
                if font.flags.contains(FontInstanceFlags::FLIP_X) {
                    left = -(left + width as i32);
                }
                if font.flags.contains(FontInstanceFlags::FLIP_Y) {
                    top = -(top - height as i32);
                }
            }
        }
        GlyphDimensions {
            left,
            top,
            width,
            height,
            advance,
        }
    }

    pub fn get_glyph_index(&mut self, font_key: FontKey, ch: char) -> Option<u32> {
        self.fonts.get(&font_key)?.face.glyph_index(ch).filter(|index| *index != 0)
    }

    pub fn get_glyph_dimensions(
        &mut self,
        font: &FontInstance,
        key: &GlyphKey,
    ) -> Option<GlyphDimensions> {
        let (glyph, scale) = self.load_glyph(font, key)?;
        Some(Self::get_glyph_dimensions_impl(&glyph, font, key, scale, true))
    }

    pub fn prepare_font(font: &mut FontInstance) {
        let preblend_enabled = font.platform_options.map_or(false, |o| o.gamma >= 0 || o.enhanced_contrast > 0);
        match font.render_mode {
            FontRenderMode::Mono => {
                // In mono mode the color of the font is irrelevant.
                font.color = ColorU::new(0xFF, 0xFF, 0xFF, 0xFF);
                // Subpixel positioning is disabled in mono mode.
                font.disable_subpixel_position();
            }
            FontRenderMode::Alpha => {
                if preblend_enabled {
                    font.color = font.color.luminance_color().quantize();
                } else {
                    // Color is unused if there is no preblend.
                    font.color = ColorU::new(0xFF, 0xFF, 0xFF, 0xFF);
                }
            }
            FontRenderMode::Subpixel => {
                if preblend_enabled {
                    font.color = font.color.quantize();
                } else {
                    // Color is unused if there is no preblend.
                    font.color = ColorU::new(0xFF, 0xFF, 0xFF, 0xFF);
                }
            }
        }
    }

    pub fn begin_rasterize(_font: &FontInstance) {
    }

    pub fn end_rasterize(_font: &FontInstance) {
    }

    pub fn rasterize_glyph(&mut self, font: &FontInstance, key: &GlyphKey) -> GlyphRasterResult {
        let (mut glyph, scale) = self.load_glyph(font, key).ok_or(GlyphRasterError::LoadFailed)?;

        // Get dimensions of the glyph, to see if we need to rasterize it.
        // Don't apply scaling to the dimensions, as the glyph cache needs to know the actual
        // footprint of the glyph.
        let dimensions = Self::get_glyph_dimensions_impl(&glyph, font, key, scale, false);
        let GlyphDimensions { mut left, mut top, width, height, .. } = dimensions;

        // For spaces and other non-printable characters, early out.
        const MOST: i32 = 0x7fff;
        if width <= 0 || height <= 0 || width > MOST || height > MOST {
            return Err(GlyphRasterError::LoadFailed);
        }

        debug!(
            "Rasterizing {:?} as {:?} with dimensions {:?}",
            key,
            font.render_mode,
            dimensions
        );

        let (mut actual_width, mut actual_height) = (width as usize, height as usize);

        // If we need padding, we will need to expand the buffer size.
        let padding = if font.use_texture_padding() { 1 } else { 0 };
        let buffer_width = actual_width + 2 * padding;
        let buffer_height = actual_height + 2 * padding;
        let mut final_buffer = vec![0u8; buffer_width * buffer_height * 4];

        // Write the pixels as BGRA8, which is what WR expects.
        let rows = final_buffer
            .chunks_exact_mut(buffer_width * 4)
            .skip(padding)
            .map(|row| row[4 * padding ..].as_chunks_mut::<4>().0);
        let write_gray = |rows: &mut dyn Iterator<Item = &mut [[u8; 4]]>, pixels: &[u8]| {
            for (row, pixels) in rows.zip(pixels.chunks_exact(width as usize)) {
                for (dest, alpha) in row.iter_mut().zip(pixels) {
                    *dest = [*alpha; 4];
                }
            }
        };
        let mut rows = rows;
        let glyph_format = match glyph {
            Glyph::Bitmap { ref bitmap, .. } => match bitmap.pixels {
                // The source is premultiplied BGRA data.
                BitmapPixels::Color(ref pixels) => {
                    for (row, pixels) in rows.zip(pixels.chunks_exact(actual_width * 4)) {
                        let pixels = pixels.as_chunks::<4>().0;
                        row[.. pixels.len()].copy_from_slice(pixels);
                    }
                    GlyphFormat::ColorBitmap
                }
                BitmapPixels::Mask(ref pixels) => {
                    write_gray(&mut rows, pixels);
                    GlyphFormat::Bitmap
                }
            },
            Glyph::Outline { ref mut outline, .. } => {
                // Move the outline curves to be at the origin, taking
                // into account the subpixel positioning.
                let (_, (dx, dy)) = Self::get_bounding_box(outline, font, key);
                outline.translate(dx, dy);

                let FontInstancePlatformOptions { lcd_filter, .. } = font.platform_options.unwrap_or_default();
                let filter = match lcd_filter {
                    FontLCDFilter::None => LcdFilter::None,
                    FontLCDFilter::Default | FontLCDFilter::Legacy => LcdFilter::Default,
                    FontLCDFilter::Light => LcdFilter::Light,
                };
                let mode = match font.render_mode {
                    FontRenderMode::Mono => Mode::Mono,
                    FontRenderMode::Alpha => Mode::Gray,
                    FontRenderMode::Subpixel if font.flags.contains(FontInstanceFlags::LCD_VERTICAL) =>
                        Mode::VerticalLcd(filter),
                    FontRenderMode::Subpixel => Mode::Lcd(filter),
                };
                let pixels = font_glyphs::rasterize(outline, actual_width, actual_height, mode);
                match mode {
                    Mode::Gray | Mode::Mono => {
                        write_gray(&mut rows, &pixels);
                        font.get_alpha_glyph_format()
                    }
                    Mode::Lcd(_) | Mode::VerticalLcd(_) => {
                        let subpixel_bgr = font.flags.contains(FontInstanceFlags::SUBPIXEL_BGR);
                        for (row, pixels) in rows.zip(pixels.chunks_exact(actual_width * 3)) {
                            for (dest, &[mut r, g, mut b]) in row.iter_mut().zip(pixels.as_chunks::<3>().0) {
                                if subpixel_bgr {
                                    mem::swap(&mut r, &mut b);
                                }
                                *dest = [b, g, r, max(max(b, g), r)];
                            }
                        }
                        font.get_subpixel_glyph_format()
                    }
                }
            }
        };

        if font.use_texture_padding() {
            left -= padding as i32;
            top += padding as i32;
            actual_width = buffer_width;
            actual_height = buffer_height;
        }

        if let Glyph::Bitmap { .. } = glyph {
            if font.synthetic_italics.is_enabled() {
                let (skew_buffer, skew_width, skew_left) = skew_bitmap(
                    &final_buffer,
                    actual_width,
                    actual_height,
                    left,
                    top,
                    font.synthetic_italics.to_skew(),
                    font.flags.contains(FontInstanceFlags::VERTICAL),
                );
                final_buffer = skew_buffer;
                actual_width = skew_width;
                left = skew_left;
            }
            if font.flags.contains(FontInstanceFlags::TRANSPOSE) {
                final_buffer = transpose_bitmap(&final_buffer, actual_width, actual_height);
                mem::swap(&mut actual_width, &mut actual_height);
                mem::swap(&mut left, &mut top);
                left -= actual_width as i32;
                top += actual_height as i32;
            }
            if font.flags.contains(FontInstanceFlags::FLIP_X) {
                flip_bitmap_x(&mut final_buffer, actual_width);
                left = -(left + actual_width as i32);
            }
            if font.flags.contains(FontInstanceFlags::FLIP_Y) {
                flip_bitmap_y(&mut final_buffer, actual_width, actual_height);
                top = -(top - actual_height as i32);
            }
        }

        Self::gamma_correct_pixels(font, &mut self.gamma_luts, &mut final_buffer, glyph_format);

        Ok(RasterizedGlyph {
            left: left as f32,
            top: top as f32,
            width: actual_width as i32,
            height: actual_height as i32,
            scale,
            format: glyph_format,
            bytes: final_buffer,
            is_packed_glyph: false,
        })
    }

    fn gamma_correct_pixels(
        font: &FontInstance,
        gamma_luts: &mut FastHashMap<(i16, i16), GammaLut>,
        pixels: &mut Vec<u8>,
        glyph_format: GlyphFormat,
    ) {
        let FontInstancePlatformOptions { gamma, enhanced_contrast, .. } =
            font.platform_options.unwrap_or_default();

        if gamma < 0 && enhanced_contrast <= 0 {
            return;
        }

        match glyph_format {
            GlyphFormat::ColorBitmap | GlyphFormat::Bitmap => return,
            _ => {}
        }

        let gamma = gamma.min(400);
        let enhanced_contrast = enhanced_contrast.clamp(0, 100);
        let g = if gamma < 0 { 1.0 } else { gamma as f32 / 100.0 };
        let c = enhanced_contrast as f32 / 100.0;

        if gamma_luts.len() > 4 {
            gamma_luts.clear();
        }
        let gamma_lut = gamma_luts
            .entry((gamma, enhanced_contrast))
            .or_insert_with(|| GammaLut::new(c, g, g));

        match font.render_mode {
            FontRenderMode::Alpha => {
                gamma_lut.preblend_grayscale(pixels, font.color);
            }
            FontRenderMode::Subpixel => {
                gamma_lut.preblend(pixels, font.color);
            }
            _ => {}
        }
    }
}

