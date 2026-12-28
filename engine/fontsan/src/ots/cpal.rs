//! `CPAL` has the colours of glyphs with several. It is written anew.

use super::facts::Facts;
use super::reader::{Checked, Reader, Refused, ensure};

pub struct Cpal {
    /// How many colours each palette has.
    pub entries: u16,
    pub bytes: Vec<u8>,
}

pub fn parse(data: &[u8], facts: &Facts) -> Checked<Cpal> {
    let mut table = Reader::new(data);
    let version = table.u16()?;
    let entries = table.u16()?;
    let palettes = table.u16()?;
    let colors = table.u16()?;
    let colors_offset = table.u32()?;
    ensure(version <= 1 && entries != 0 && palettes != 0 && entries <= colors)?;
    let mut firsts = Vec::new();
    for _ in 0..palettes {
        let first = table.u16()?;
        ensure(first <= colors - entries)?;
        firsts.extend(first.to_be_bytes());
    }
    let (mut types, mut labels, mut entry_labels) = (0, 0, 0);
    if version == 1 {
        types = table.u32()?;
        labels = table.u32()?;
        entry_labels = table.u32()?;
    }
    let header = table.offset() as u64;
    let records = table.part(colors_offset, header)?.bytes(4 * usize::from(colors))?;

    let mut bytes = Vec::with_capacity(data.len());
    for number in [version, entries, palettes, colors] {
        bytes.extend(number.to_be_bytes());
    }
    bytes.extend((header as u32).to_be_bytes());
    bytes.extend(firsts);
    if version == 1 {
        let mut parts = Vec::new();
        let start = header as usize + records.len();
        for (offset, size, count) in [(types, 4, palettes), (labels, 2, palettes), (entry_labels, 2, entries)] {
            let mut written = 0;
            if offset != 0 {
                written = (start + parts.len()) as u32;
                let mut part = table.part(offset, header)?;
                for _ in 0..count {
                    if size == 4 {
                        // Whether it fits a light or a dark background. The rest is reserved.
                        parts.extend((part.u32()? & 3).to_be_bytes());
                    } else {
                        parts.extend(label(part.u16()?, facts)?.to_be_bytes());
                    }
                }
            }
            bytes.extend(written.to_be_bytes());
        }
        bytes.extend(records);
        bytes.extend(parts);
    } else {
        bytes.extend(records);
    }
    Ok(Cpal { entries, bytes })
}

/// None in place of a name that the font does not have.
fn label(id: u16, facts: &Facts) -> Checked<u16> {
    const NONE: u16 = 0xffff;
    let names = facts.name_ids.as_ref().ok_or(Refused)?;
    Ok(if names.contains(&id) { id } else { NONE })
}
