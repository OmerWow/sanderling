use super::writer::Writer;
use super::{Reader, Refused};

/// How many names every font has without giving them.
const STANDARD_NAMES: usize = 258;

pub(crate) struct Post<'a> {
    version: u32,
    /// From the italic angle to whether all glyphs are equally wide.
    italic_angle: u32,
    underline: i16,
    underline_thickness: i16,
    is_fixed_pitch: u32,
    /// The number of glyphs, their names' numbers, and the names. Only in version 2.
    names: &'a [u8],
}

impl<'a> Post<'a> {
    pub(crate) fn parse(data: &'a [u8], glyphs: u16) -> Result<Self, Refused> {
        let mut table = Reader::new(data);
        let version = table.u32()?;
        if !matches!(version, 0x0001_0000 | 0x0002_0000 | 0x0003_0000) {
            return Err(Refused);
        }
        let mut post = Self {
            version,
            italic_angle: table.u32()?,
            underline: table.i16()?,
            underline_thickness: table.i16()?,
            is_fixed_pitch: table.u32()?,
            names: &[],
        };
        // How much memory the font needs, which nothing uses.
        table.skip(16)?;
        if post.underline_thickness < 0 {
            post.underline_thickness = 1;
        }
        if version != 0x0002_0000 {
            return Ok(post);
        }

        let names_start = table.offset();
        let count = table.u16()?;
        if count == 0 {
            if usize::from(glyphs) > STANDARD_NAMES {
                return Err(Refused);
            }
            post.version = 0x0001_0000;
            return Ok(post);
        }
        if count != glyphs {
            return Err(Refused);
        }
        let mut highest = 0;
        for _ in 0..count {
            highest = highest.max(usize::from(table.u16()?));
        }
        let mut strings = &data[table.offset()..];
        let mut string_count = 0;
        while let Some((length, rest)) = strings.split_first() {
            let (string, rest) = rest.split_at_checked((*length).into()).ok_or(Refused)?;
            if string.contains(&0) {
                return Err(Refused);
            }
            string_count += 1;
            strings = rest;
        }
        if highest >= STANDARD_NAMES + string_count {
            return Err(Refused);
        }
        post.names = &data[names_start..];
        Ok(post)
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>, is_cff: bool) {
        let version = if is_cff { 0x0003_0000 } else { self.version };
        out.put_u32(version);
        out.put_u32(self.italic_angle);
        out.put_i16(self.underline);
        out.put_i16(self.underline_thickness);
        out.put_u32(self.is_fixed_pitch);
        out.extend_from_slice(&[0; 16]);
        if version == 0x0002_0000 {
            out.extend_from_slice(self.names);
        }
    }
}
