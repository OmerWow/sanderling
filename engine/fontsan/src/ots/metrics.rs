//! `head`, `maxp`, `OS/2`, `hhea` with `hmtx`, `vhea` with `vmtx`, and `VORG`.

use super::writer::Writer;
use super::{Failure, Reader, Refused};

pub(crate) struct Head {
    revision: u32,
    pub(crate) flags: u16,
    units_per_em: u16,
    created: [u8; 8],
    modified: [u8; 8],
    bounds: [i16; 4],
    pub(crate) mac_style: u16,
    min_ppem: u16,
    pub(crate) has_long_offsets: bool,
}

const HEAD_MAGIC: u32 = 0x5F0F_3CF5;

impl Head {
    pub(crate) fn parse(data: &[u8]) -> Result<Self, Refused> {
        let mut table = Reader::new(data);
        if table.u32()? >> 16 != 1 {
            return Err(Refused);
        }
        let revision = table.u32()?;
        // The checksum, which is written at the end.
        table.skip(4)?;
        if table.u32()? != HEAD_MAGIC {
            return Err(Refused);
        }
        // Bits 0 to 4 and 11 to 13.
        let flags = table.u16()? & 0x381f;
        let units_per_em = table.u16()?;
        if !(16..=16384).contains(&units_per_em) {
            return Err(Refused);
        }
        let (created, modified) = (table.raw64()?, table.raw64()?);
        let bounds = [table.i16()?, table.i16()?, table.i16()?, table.i16()?];
        let [x_min, y_min, x_max, y_max] = bounds;
        if x_min > x_max || y_min > y_max {
            return Err(Refused);
        }
        let mac_style = table.u16()? & 0x7f;
        let min_ppem = table.u16()?;
        // The direction, which nothing uses.
        table.skip(2)?;
        let has_long_offsets = match table.i16()? {
            0 => false,
            1 => true,
            _ => return Err(Refused),
        };
        if table.i16()? != 0 {
            return Err(Refused);
        }
        Ok(Self {
            revision,
            flags,
            units_per_em,
            created,
            modified,
            bounds,
            mac_style,
            min_ppem,
            has_long_offsets,
        })
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        out.put_u32(0x0001_0000);
        out.put_u32(self.revision);
        out.put_u32(0);
        out.put_u32(HEAD_MAGIC);
        out.put_u16(self.flags);
        out.put_u16(self.units_per_em);
        out.extend_from_slice(&self.created);
        out.extend_from_slice(&self.modified);
        for bound in self.bounds {
            out.put_i16(bound);
        }
        out.put_u16(self.mac_style);
        out.put_u16(self.min_ppem);
        out.put_i16(2);
        out.put_i16(self.has_long_offsets.into());
        out.put_i16(0);
    }
}

pub(crate) struct Maxp {
    pub(crate) glyphs: u16,
    /// Only for fonts with TrueType outlines.
    pub(crate) limits: Option<Limits>,
}

/// The glyphs are measured against these, and those that are too low are raised.
pub(crate) struct Limits {
    pub(crate) points: u16,
    contours: u16,
    pub(crate) composite_points: u16,
    composite_contours: u16,
    zones: u16,
    /// Twilight points, storage, functions, instruction definitions and stack.
    program: [u16; 5],
    pub(crate) instructions: u16,
    components: u16,
    pub(crate) component_depth: u16,
}

impl Maxp {
    pub(crate) fn parse(data: &[u8]) -> Result<Self, Refused> {
        let mut table = Reader::new(data);
        let version = table.u32()?;
        if version >> 16 > 1 {
            return Err(Refused);
        }
        let glyphs = table.u16()?;
        if glyphs == 0 {
            return Err(Refused);
        }
        let limits = if version == 0x5000 {
            None
        } else {
            Limits::parse(&mut table).ok()
        };
        Ok(Self { glyphs, limits })
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        out.put_u32(if self.limits.is_some() {
            0x0001_0000
        } else {
            0x5000
        });
        out.put_u16(self.glyphs);
        if let Some(limits) = &self.limits {
            out.put_u16(limits.points);
            out.put_u16(limits.contours);
            out.put_u16(limits.composite_points);
            out.put_u16(limits.composite_contours);
            out.put_u16(limits.zones);
            for limit in limits.program {
                out.put_u16(limit);
            }
            out.put_u16(limits.instructions);
            out.put_u16(limits.components);
            out.put_u16(limits.component_depth);
        }
    }
}

impl Limits {
    fn parse(table: &mut Reader) -> Result<Self, Refused> {
        Ok(Self {
            points: table.u16()?,
            contours: table.u16()?,
            composite_points: table.u16()?,
            composite_contours: table.u16()?,
            // Some Japanese fonts have other numbers.
            zones: table.u16()?.clamp(1, 2),
            program: [
                table.u16()?,
                table.u16()?,
                table.u16()?,
                table.u16()?,
                table.u16()?,
            ],
            instructions: table.u16()?,
            components: table.u16()?,
            component_depth: table.u16()?,
        })
    }
}

pub(crate) struct Os2 {
    version: u16,
    /// From the average width to the class of the family.
    measures: [i16; 15],
    panose: [u8; 10],
    /// The ranges of characters, and the vendor.
    ranges: [u32; 5],
    selection: u16,
    pub(crate) first_character: u16,
    pub(crate) last_character: u16,
    /// The ascender, descender and gap for typography, and the ascent and descent on Windows.
    lines: [i16; 5],
    code_pages: [u32; 2],
    x_height: i16,
    cap_height: i16,
    /// The default character, the one for breaks, and the longest context.
    characters: [u16; 3],
    optical_sizes: [u16; 2],
}

impl Os2 {
    pub(crate) fn parse(data: &[u8], head: &mut Head) -> Result<Self, Refused> {
        let mut table = Reader::new(data);
        let version = table.u16()?;
        let mut measures = [0; 15];
        for measure in &mut measures {
            *measure = table.i16()?;
        }
        if version > 5 {
            return Err(Refused);
        }
        let [_, weight, width, kind, sub_x, sub_y, _, _, super_x, super_y, _, _, strikeout, ..] =
            &mut measures;
        *weight = (*weight as u16).clamp(1, 1000) as i16;
        *width = (*width as u16).clamp(1, 9) as i16;
        // At most one of the lowest bits may be set.
        let mut embedding = *kind as u16;
        if embedding & 2 != 0 {
            embedding &= 0xfff3;
        } else if embedding & 4 != 0 {
            embedding &= 0xfff4;
        } else if embedding & 8 != 0 {
            embedding &= 0xfff9;
        }
        *kind = (embedding & 0x30f) as i16;
        for size in [sub_x, sub_y, super_x, super_y, strikeout] {
            *size = (*size).max(0);
        }

        let mut panose = [0; 10];
        for byte in &mut panose {
            *byte = table.u8()?;
        }
        let mut ranges = [0; 5];
        for range in &mut ranges {
            *range = table.u32()?;
        }
        let mut selection = table.u16()?;
        let (first, last_character) = (table.u16()?, table.u16()?);
        let mut lines = [0; 5];
        for line in &mut lines {
            *line = table.i16()?;
        }
        lines[2] = lines[2].max(0);

        // A regular font is neither italic nor bold.
        if selection & 0x40 != 0 {
            selection &= 0xffde;
        }
        // `head` must say the same.
        if selection & 1 != 0 {
            head.mac_style |= 2;
        }
        if selection & 2 != 0 {
            head.mac_style |= 4;
        }
        if selection & 0x40 != 0 {
            head.mac_style &= 0xfffc;
        }

        let mut os2 = Self {
            version,
            measures,
            panose,
            ranges,
            selection: selection & 0x3ff,
            first_character: first.min(last_character),
            last_character,
            lines,
            code_pages: [0; 2],
            x_height: 0,
            cap_height: 0,
            characters: [0; 3],
            optical_sizes: [0; 2],
        };
        // Some fonts claim a newer version than they have the fields for.
        if version < 1 || data.len() < 84 {
            os2.version = 0;
            return Ok(os2);
        }
        os2.code_pages = [table.u32()?, table.u32()?];
        if version < 2 || data.len() < 96 {
            os2.version = 1;
            return Ok(os2);
        }
        os2.x_height = table.i16()?.max(0);
        os2.cap_height = table.i16()?.max(0);
        os2.characters = [table.u16()?, table.u16()?, table.u16()?];
        if version >= 5 {
            os2.optical_sizes = [table.u16()?.min(0xfffe), table.u16()?.max(2)];
        }
        Ok(os2)
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        out.put_u16(self.version);
        for measure in self.measures {
            out.put_i16(measure);
        }
        out.extend_from_slice(&self.panose);
        for range in self.ranges {
            out.put_u32(range);
        }
        out.put_u16(self.selection);
        out.put_u16(self.first_character);
        out.put_u16(self.last_character);
        for line in self.lines {
            out.put_i16(line);
        }
        if self.version >= 1 {
            for pages in self.code_pages {
                out.put_u32(pages);
            }
        }
        if self.version >= 2 {
            out.put_i16(self.x_height);
            out.put_i16(self.cap_height);
            for character in self.characters {
                out.put_u16(character);
            }
        }
        if self.version >= 5 {
            for size in self.optical_sizes {
                out.put_u16(size);
            }
        }
    }
}

/// `hhea` or `vhea`.
pub(crate) struct LineHeader {
    version: u32,
    ascent: i16,
    descent: i16,
    gap: i16,
    /// The largest advance, the smallest side bearings, the extent, and the slope of the caret.
    limits: [i16; 6],
    caret_offset: i16,
    metrics: u16,
}

impl LineHeader {
    pub(crate) fn parse_horizontal(data: &[u8], head: &Head, glyphs: u16) -> Result<Self, Refused> {
        Self::parse(data, head, glyphs, |version| version >> 16 == 1)
    }

    pub(crate) fn parse_vertical(data: &[u8], head: &Head, glyphs: u16) -> Result<Self, Refused> {
        Self::parse(data, head, glyphs, |version| {
            matches!(version, 0x0001_0000 | 0x0001_1000)
        })
    }

    fn parse(
        data: &[u8],
        head: &Head,
        glyphs: u16,
        is_known: impl Fn(u32) -> bool,
    ) -> Result<Self, Refused> {
        let mut table = Reader::new(data);
        let version = table.u32()?;
        if !is_known(version) {
            return Err(Refused);
        }
        let ascent = table.i16()?.max(0);
        let descent = table.i16()?;
        let gap = table.i16()?.max(0);
        let mut limits = [0; 6];
        for limit in &mut limits {
            *limit = table.i16()?;
        }
        let mut caret_offset = table.i16()?;
        if head.mac_style & 2 == 0 {
            // Only in italic fonts.
            caret_offset = 0;
        }
        table.skip(8)?;
        if table.i16()? != 0 {
            return Err(Refused);
        }
        let metrics = table.u16()?;
        if metrics > glyphs {
            return Err(Refused);
        }
        Ok(Self {
            version,
            ascent,
            descent,
            gap,
            limits,
            caret_offset,
            metrics,
        })
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        out.put_u32(self.version);
        out.put_i16(self.ascent);
        out.put_i16(self.descent);
        out.put_i16(self.gap);
        for limit in self.limits {
            out.put_i16(limit);
        }
        out.put_i16(self.caret_offset);
        out.extend_from_slice(&[0; 10]);
        out.put_u16(self.metrics);
    }

    /// Checks `hmtx` or `vmtx`, and returns the part of it that belongs to glyphs.
    pub(crate) fn advances<'a>(&self, data: &'a [u8], glyphs: u16) -> Result<&'a [u8], Refused> {
        if self.metrics == 0 || self.metrics > glyphs {
            return Err(Refused);
        }
        let length = 4 * usize::from(self.metrics) + 2 * usize::from(glyphs - self.metrics);
        data.get(..length).ok_or(Refused)
    }
}

/// Checks `VORG`, and returns the part of it that is in use.
pub(crate) fn vertical_origins(data: &[u8]) -> Result<&[u8], Failure> {
    let mut table = Reader::new(data);
    let version = (table.u16()?, table.u16()?);
    table.skip(2)?;
    let records = table.u16()?;
    if version != (1, 0) {
        return Err(Failure::Table);
    }
    let mut last = None;
    for _ in 0..records {
        let glyph = table.u16()?;
        table.skip(2)?;
        if last.is_some_and(|last| glyph <= last) {
            return Err(Failure::Table);
        }
        last = Some(glyph);
    }
    Ok(&data[..table.offset()])
}
