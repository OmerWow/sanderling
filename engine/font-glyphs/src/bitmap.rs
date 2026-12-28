//! Glyphs that are pictures, such as emoji.

use std::io::Cursor;

use skrifa::font::glyph::bitmap::{BitmapGlyph, Origin, Pixels};

/// Pictures in fonts are at most a few hundred pixels large.
const MOST_PIXELS: usize = 1 << 24;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BitmapPixels {
    /// Blue, green, red and alpha. The colors are multiplied by the last.
    Color(Vec<u8>),
    /// How dark each pixel is.
    Mask(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// From the origin of the glyph to the left edge.
    pub left: i32,
    /// From the baseline up to the top edge.
    pub top: i32,
    pub width: usize,
    pub height: usize,
    /// In rows from the top down.
    pub pixels: BitmapPixels,
}

/// Where a picture is, without its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placement {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: usize,
    pub(crate) height: usize,
}

impl Placement {
    pub(crate) fn of(glyph: &BitmapGlyph) -> Self {
        let height = glyph.height() as i32;
        Self {
            left: glyph.inner_x_bearing(),
            top: match glyph.origin() {
                Origin::TopLeft => glyph.inner_y_bearing(),
                Origin::BottomLeft => glyph.inner_y_bearing() + height,
            },
            width: glyph.width() as usize,
            height: glyph.height() as usize,
        }
    }
}

impl Bitmap {
    pub(crate) fn read(glyph: &BitmapGlyph) -> Option<Self> {
        let Placement {
            left,
            mut top,
            mut width,
            mut height,
        } = Placement::of(glyph);
        if width.checked_mul(height)? > MOST_PIXELS {
            return None;
        }
        let pixels = match glyph.pixels() {
            Pixels::Png(data) => {
                let image = decode_png(data)?;
                // The size in the image is the one that counts.
                if glyph.origin() == Origin::BottomLeft {
                    top += image.height as i32 - height as i32;
                }
                (width, height) = (image.width, image.height);
                BitmapPixels::Color(image.pixels)
            }
            Pixels::Bgra(color) => BitmapPixels::Color(color.rows().flatten().copied().collect()),
            Pixels::Mask(mask) => {
                let mut pixels = vec![0; mask.decoded_len()];
                mask.decode_into(&mut pixels).then_some(())?;
                BitmapPixels::Mask(pixels)
            }
        };
        let bytes_per_pixel = match pixels {
            BitmapPixels::Color(_) => 4,
            BitmapPixels::Mask(_) => 1,
        };
        let (BitmapPixels::Color(bytes) | BitmapPixels::Mask(bytes)) = &pixels;
        (bytes.len() == width * height * bytes_per_pixel).then_some(())?;
        Some(Self {
            left,
            top,
            width,
            height,
            pixels,
        })
    }

    /// Makes lines wider by this many pixels. Colored pictures stay as they are.
    pub(crate) fn embolden(&mut self, strength: usize) {
        let BitmapPixels::Mask(pixels) = &mut self.pixels else {
            return;
        };
        let (width, height) = (self.width + strength, self.height + strength);
        let mut bold = vec![0_u8; width * height];
        if self.width > 0 {
            for (y, row) in pixels.chunks_exact(self.width).enumerate() {
                for (x, dark) in row.iter().enumerate().filter(|(_, dark)| **dark != 0) {
                    for y in y..=y + strength {
                        for pixel in &mut bold[y * width + x..=y * width + x + strength] {
                            *pixel = (*pixel).max(*dark);
                        }
                    }
                }
            }
        }
        *pixels = bold;
        (self.width, self.height) = (width, height);
        self.top += strength as i32;
    }
}

struct Image {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

fn decode_png(data: &[u8]) -> Option<Image> {
    let limits = png::Limits {
        bytes: 4 * MOST_PIXELS,
    };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(data), limits);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut image = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut image).ok()?;
    image.truncate(info.buffer_size());
    let (width, height) = (info.width as usize, info.height as usize);
    if width.checked_mul(height)? > MOST_PIXELS {
        return None;
    }
    let mut pixels = Vec::with_capacity(4 * width * height);
    let mut push = |red: u8, green: u8, blue: u8, alpha: u8| {
        let multiply = |color: u8| {
            let product = u32::from(color) * u32::from(alpha) + 0x80;
            ((product + (product >> 8)) >> 8) as u8
        };
        pixels.extend_from_slice(&[multiply(blue), multiply(green), multiply(red), alpha]);
    };
    match info.color_type {
        png::ColorType::Rgba => image
            .as_chunks()
            .0
            .iter()
            .for_each(|[red, green, blue, alpha]| push(*red, *green, *blue, *alpha)),
        png::ColorType::Rgb => image
            .as_chunks()
            .0
            .iter()
            .for_each(|[red, green, blue]| push(*red, *green, *blue, 255)),
        png::ColorType::GrayscaleAlpha => image
            .as_chunks()
            .0
            .iter()
            .for_each(|[gray, alpha]| push(*gray, *gray, *gray, *alpha)),
        png::ColorType::Grayscale => image
            .iter()
            .for_each(|gray| push(*gray, *gray, *gray, 255)),
        png::ColorType::Indexed => return None,
    }
    Some(Image {
        width,
        height,
        pixels,
    })
}
