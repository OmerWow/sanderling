use std::collections::BTreeSet;

use super::metrics::Os2;
use super::writer::Writer;
use super::{log2, Reader, Refused};

const LAST_CHARACTER: u32 = 0x10_ffff;

/// The subtables that are kept. All others are for old systems.
#[derive(Default)]
pub(crate) struct Cmap<'a> {
    unicode: Option<&'a [u8]>,
    variations: Option<Vec<u8>>,
    mac_roman: Option<&'a [u8]>,
    symbols: Option<&'a [u8]>,
    windows: Option<&'a [u8]>,
    /// Groups of characters beyond the first 65,536.
    full: Option<&'a [u8]>,
    /// Groups of characters that share a glyph.
    fallback: Option<&'a [u8]>,
}

struct Entry {
    platform: u16,
    encoding: u16,
    offset: usize,
    format: u16,
    length: usize,
}

impl<'a> Cmap<'a> {
    pub(crate) fn parse(data: &'a [u8], glyphs: u16, os2: &mut Os2) -> Result<Self, Refused> {
        let mut table = Reader::new(data);
        let (version, count) = (table.u16()?, table.u16()?);
        if version != 0 || count == 0 {
            return Err(Refused);
        }
        let mut entries = Vec::with_capacity(count.into());
        for _ in 0..count {
            entries.push(Entry {
                platform: table.u16()?,
                encoding: table.u16()?,
                offset: table.u32()? as usize,
                format: 0,
                length: 0,
            });
        }
        let header_end = table.offset();
        for entry in &mut entries {
            if entry.offset < header_end || entry.offset >= data.len() {
                return Err(Refused);
            }
            table.seek(entry.offset);
            entry.format = table.u16()?;
            match entry.format {
                0 | 4 => {
                    entry.length = table.u16()?.into();
                    table.skip(2)?;
                }
                12 | 13 => {
                    table.skip(2)?;
                    entry.length = table.u32()? as usize;
                    table.skip(4)?;
                }
                14 => entry.length = table.u32()? as usize,
                _ => {}
            }
            if entry.length > data.len() - entry.offset {
                return Err(Refused);
            }
        }
        check_overlaps(&entries)?;

        let mut cmap = Self::default();
        for entry in &entries {
            let subtable = &data[entry.offset..entry.offset + entry.length];
            match (entry.platform, entry.encoding, entry.format) {
                (0, 0 | 1, 4) | (3, 1, 4) => {
                    check_segments(subtable, glyphs, os2)?;
                    cmap.windows = Some(subtable);
                }
                (0, 3, 4) => {
                    check_segments(subtable, glyphs, os2)?;
                    cmap.unicode = Some(subtable);
                }
                (3, 0, 4) => {
                    check_segments(subtable, glyphs, os2)?;
                    cmap.symbols = Some(subtable);
                }
                (0, 3 | 4, 12) | (3, 10, 12) => cmap.full = Some(groups(subtable, glyphs, false)?),
                (3, 10, 13) => cmap.fallback = Some(groups(subtable, glyphs, true)?),
                (0, 5, 14) => cmap.variations = Some(variations(subtable)?),
                (1, 0, 0) => {
                    let glyphs = subtable.get(6..6 + 256).ok_or(Refused)?;
                    cmap.mac_roman.get_or_insert(glyphs);
                }
                _ => {}
            }
        }
        if cmap.symbols.is_some() {
            // Both together make no sense, and it is the symbols that are right.
            cmap.windows = None;
        }
        let has_characters = cmap.unicode.is_some()
            || cmap.symbols.is_some()
            || cmap.windows.is_some()
            || cmap.full.is_some()
            || cmap.fallback.is_some();
        has_characters.then_some(cmap).ok_or(Refused)
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        let mut subtables: Vec<(u16, u16, Vec<u8>)> = Vec::new();
        let mut add = |platform, encoding, subtable: Option<&[u8]>| {
            if let Some(subtable) = subtable {
                subtables.push((platform, encoding, subtable.to_vec()));
            }
        };
        add(0, 3, self.unicode);
        add(0, 5, self.variations.as_deref());
        if let Some(glyphs) = self.mac_roman {
            let mut subtable = Vec::with_capacity(6 + glyphs.len());
            subtable.put_u16(0);
            subtable.put_u16(6 + glyphs.len() as u16);
            subtable.put_u16(0);
            subtable.extend_from_slice(glyphs);
            add(1, 0, Some(&subtable));
        }
        add(3, 0, self.symbols);
        add(3, 1, self.windows);
        for (format, groups) in [(12, self.full), (13, self.fallback)] {
            let Some(groups) = groups else { continue };
            let mut subtable = Vec::with_capacity(16 + groups.len());
            subtable.put_u16(format);
            subtable.put_u16(0);
            subtable.put_u32(16 + groups.len() as u32);
            subtable.put_u32(0);
            subtable.put_u32((groups.len() / 12) as u32);
            subtable.extend_from_slice(groups);
            add(3, 10, Some(&subtable));
        }

        out.put_u16(0);
        out.put_u16(subtables.len() as u16);
        let mut offset = 4 + 8 * subtables.len();
        for (platform, encoding, subtable) in &subtables {
            out.put_u16(*platform);
            out.put_u16(*encoding);
            out.put_u32(offset as u32);
            offset += subtable.len();
        }
        for (_, _, subtable) in &subtables {
            out.extend_from_slice(subtable);
        }
    }
}

/// Subtables may be the same, but not overlap in another way.
fn check_overlaps(entries: &[Entry]) -> Result<(), Refused> {
    let places: BTreeSet<_> = entries
        .iter()
        .map(|entry| (entry.offset, entry.offset + entry.length))
        .collect();
    let mut edges: Vec<_> = places
        .iter()
        .flat_map(|(start, end)| [(*start, 1), (*end, 0)])
        .collect();
    edges.sort_unstable();
    let mut open = 0;
    for (_, is_start) in edges {
        open += if is_start == 1 { 1 } else { -1 };
        if open > 1 {
            return Err(Refused);
        }
    }
    Ok(())
}

struct Segment {
    start: u16,
    end: u16,
    delta: u16,
    range_offset: u16,
    /// Where `range_offset` is, which it counts from.
    place: usize,
}

/// Format 4, which is kept as it is. Every character is looked up, to see that this finds a glyph
/// and stays inside the table.
fn check_segments(data: &[u8], glyphs: u16, os2: &mut Os2) -> Result<(), Refused> {
    let mut table = Reader::new(data);
    table.skip(4)?;
    if table.u16()? != 0 {
        return Err(Refused);
    }
    let double_count = table.u16()?;
    let (search_range, entry_selector, range_shift) = (table.u16()?, table.u16()?, table.u16()?);
    if double_count % 2 != 0 || double_count == 0 {
        return Err(Refused);
    }
    let count = double_count / 2;
    let expected = log2(count);
    if search_range != 2 << expected
        || entry_selector != expected
        || range_shift != double_count - search_range
    {
        return Err(Refused);
    }

    let mut segments: Vec<Segment> = Vec::with_capacity(count.into());
    for _ in 0..count {
        segments.push(Segment {
            start: 0,
            end: table.u16()?,
            delta: 0,
            range_offset: 0,
            place: 0,
        });
    }
    if table.u16()? != 0 {
        return Err(Refused);
    }
    for segment in &mut segments {
        segment.start = table.u16()?;
    }
    for segment in &mut segments {
        segment.delta = table.u16()?;
    }
    let last = segments.len() - 1;
    for (index, segment) in segments.iter_mut().enumerate() {
        segment.place = table.offset();
        segment.range_offset = table.u16()?;
        if segment.range_offset % 2 != 0 {
            // Some programs write 65535 for the last one.
            if index != last {
                return Err(Refused);
            }
            segment.range_offset = 0;
        }
    }

    for index in 1..segments.len() {
        let (before, segment) = (&segments[index - 1], &segments[index]);
        let is_end = |segment: &Segment| segment.start == 0xffff && segment.end == 0xffff;
        if index == last && is_end(before) && is_end(segment) {
            // Some fonts end twice.
            continue;
        }
        if segment.end <= before.end || segment.start <= before.end {
            return Err(Refused);
        }
        // These are wrong in many fonts.
        if os2.first_character != 0xffff && segment.start != 0xffff {
            os2.first_character = os2.first_character.min(segment.start);
        }
        if os2.last_character != 0xffff && segment.end != 0xffff {
            os2.last_character = os2.last_character.max(segment.end);
        }
    }
    if (segments[last].start, segments[last].end) != (0xffff, 0xffff) {
        return Err(Refused);
    }

    for segment in &segments {
        for character in segment.start..=segment.end {
            let glyph = if segment.range_offset == 0 {
                character.wrapping_add(segment.delta)
            } else {
                let place = segment.place
                    + usize::from(segment.range_offset)
                    + 2 * usize::from(character - segment.start);
                table.seek(place);
                table.u16()?
            };
            if glyph >= glyphs {
                return Err(Refused);
            }
        }
    }
    Ok(())
}

/// Checks format 12, or 13 with `is_shared`, and returns its groups.
fn groups(data: &[u8], glyphs: u16, is_shared: bool) -> Result<&[u8], Refused> {
    let mut table = Reader::new(data);
    table.skip(8)?;
    if table.u32()? != 0 {
        return Err(Refused);
    }
    let count = table.u32()? as usize;
    if count == 0 || table.remaining() / 12 < count {
        return Err(Refused);
    }
    let first = table.offset();
    let mut last_end = None;
    for _ in 0..count {
        let (start, end, glyph) = (table.u32()?, table.u32()?, table.u32()?);
        if start > LAST_CHARACTER || end > LAST_CHARACTER || glyph > 0xffff {
            return Err(Refused);
        }
        let is_valid = if is_shared {
            glyph < glyphs.into()
        } else {
            start <= end && glyph + (end - start) <= glyphs.into()
        };
        if !is_valid || last_end.is_some_and(|last| start <= last) {
            return Err(Refused);
        }
        last_end = Some(end.max(start));
    }
    Ok(&data[first..table.offset()])
}

/// Format 14, characters followed by a variation selector. Returns it with only what was checked.
fn variations(data: &[u8]) -> Result<Vec<u8>, Refused> {
    let mut table = Reader::new(data);
    table.skip(6)?;
    let count = table.u32()? as usize;
    // There are no more selectors.
    if count == 0 || count > 259 {
        return Err(Refused);
    }
    let mut records = Vec::with_capacity(count);
    let mut last = None;
    for _ in 0..count {
        let selector = table.u24()?;
        let (default, other) = (table.u32()? as usize, table.u32()? as usize);
        if !matches!(selector, 0x180b..=0x180d | 0xfe00..=0xfe0f | 0xe0100..=0xe01ef)
            || last.is_some_and(|last| selector <= last)
            || (default == 0 && other == 0)
            || default >= data.len()
            || other >= data.len()
        {
            return Err(Refused);
        }
        last = Some(selector);
        records.push((default, other));
    }

    let mut out = vec![0; data.len()];
    let mut keep = |start: usize, end: usize| out[start..end].copy_from_slice(&data[start..end]);
    keep(0, table.offset());
    for (default, other) in records {
        if default != 0 {
            table.seek(default);
            let count = table.u32()? as usize;
            if count == 0 || table.remaining() / 4 < count {
                return Err(Refused);
            }
            let mut last = 0;
            for _ in 0..count {
                let (character, more) = (table.u24()?, table.u8()?);
                if character == 0 || character > LAST_CHARACTER || character <= last {
                    return Err(Refused);
                }
                last = character + u32::from(more);
            }
            keep(default, table.offset());
        }
        if other != 0 {
            table.seek(other);
            let count = table.u32()? as usize;
            if count == 0 || table.remaining() / 5 < count {
                return Err(Refused);
            }
            let mut last = 0;
            for _ in 0..count {
                let (character, glyph) = (table.u24()?, table.u16()?);
                if glyph == 0 || character > LAST_CHARACTER || character <= last {
                    return Err(Refused);
                }
                last = character;
            }
            keep(other, table.offset());
        }
    }
    if table.offset() != data.len() {
        return Err(Refused);
    }
    Ok(out)
}
