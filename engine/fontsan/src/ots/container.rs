//! The files that fonts come in, and the font as a whole.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::panic::catch_unwind;

use flate2::{Decompress, FlushDecompress, Status};

use super::metrics::{Head, LineHeader, Maxp, Os2};
use super::name::Name;
use super::post::Post;
use super::writer::Writer;
use super::{
    cff, cmap::Cmap, colr, cpal, device, gdef, glyf, gpos, gsub, kern, log2, math, metrics, stat,
    variable, Facts, Failure, Reader, Refused,
};

const MOST_BYTES: usize = 1 << 30;
const MOST_UNPACKED_BYTES: usize = 300 << 20;
const MOST_UNPACKED_BYTES_OF_TABLE: usize = 150 << 20;

const TRUE_TYPE: u32 = 0x0001_0000;
const OPEN_TYPE: u32 = tag(b"OTTO");
const APPLE: u32 = tag(b"true");

const fn tag(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

/// Where a table is in a file.
struct Entry {
    tag: u32,
    offset: usize,
    length: usize,
    /// The same as `length` if it is not packed.
    unpacked_length: usize,
}

/// Returns a font that has only what was checked, unpacked. Of a collection it is the first one.
pub(crate) fn process(data: &[u8]) -> Result<Vec<u8>, Refused> {
    if data.len() > MOST_BYTES {
        return Err(Refused);
    }
    match data.first_chunk() {
        Some(b"wOFF") => woff(data),
        Some(b"wOF2") => woff2(data),
        Some(b"ttcf") => collection(data),
        Some(_) => single(data, 0),
        None => Err(Refused),
    }
}

fn sfnt_version(version: u32) -> Result<(), Refused> {
    // What is written depends on the outlines.
    matches!(version, TRUE_TYPE | OPEN_TYPE | APPLE)
        .then_some(())
        .ok_or(Refused)
}

fn single(data: &[u8], start: usize) -> Result<Vec<u8>, Refused> {
    let mut file = Reader::new(data.get(start..).ok_or(Refused)?);
    sfnt_version(file.u32()?)?;
    let count = file.u16()?;
    if !(1..4096).contains(&count) {
        return Err(Refused);
    }
    // Three numbers for searching, which are wrong in many fonts.
    file.skip(6)?;
    let mut entries = Vec::with_capacity(count.into());
    for _ in 0..count {
        let tag = file.u32()?;
        file.skip(4)?;
        let (offset, length) = (file.u32()? as usize, file.u32()? as usize);
        entries.push(Entry {
            tag,
            offset,
            length,
            unpacked_length: length,
        });
    }
    tables(data, &entries, file.offset(), false)
}

fn collection(data: &[u8]) -> Result<Vec<u8>, Refused> {
    let mut file = Reader::new(data);
    file.skip(4)?;
    if !matches!(file.u32()?, 0x0001_0000 | 0x0002_0000) {
        return Err(Refused);
    }
    let count = file.u32()?;
    if !(1..=0x10000).contains(&count) {
        return Err(Refused);
    }
    // Pages have no way to ask for another one.
    let first = file.u32()? as usize;
    single(data, first)
}

fn woff(data: &[u8]) -> Result<Vec<u8>, Refused> {
    let mut file = Reader::new(data);
    file.skip(4)?;
    sfnt_version(file.u32()?)?;
    if file.u32()? as usize != data.len() {
        return Err(Refused);
    }
    let (count, reserved) = (file.u16()?, file.u16()?);
    if count == 0 || reserved != 0 {
        return Err(Refused);
    }
    let total = u64::from(file.u32()?);
    // The version of the font.
    file.skip(4)?;
    let (meta_offset, meta_length) = (file.u32()? as usize, file.u32()? as usize);
    file.skip(4)?;
    let (private_offset, private_length) = (file.u32()? as usize, file.u32()? as usize);

    let mut entries = Vec::with_capacity(count.into());
    let mut expected_total = 12 + 16 * u64::from(count);
    for _ in 0..count {
        let entry = Entry {
            tag: file.u32()?,
            offset: file.u32()? as usize,
            length: file.u32()? as usize,
            unpacked_length: file.u32()? as usize,
        };
        file.skip(4)?;
        expected_total += (entry.unpacked_length as u64).next_multiple_of(4);
        entries.push(entry);
    }
    if total != expected_total {
        return Err(Refused);
    }

    // Everything must follow on each other without gaps.
    let first = entries.iter().map(|entry| entry.offset).min();
    if first != Some(file.offset().next_multiple_of(4)) {
        return Err(Refused);
    }
    let last = entries.iter().max_by_key(|entry| entry.offset);
    let mut end = last.map_or(0, |entry| entry.offset + entry.length);
    for (offset, length) in [(meta_offset, meta_length), (private_offset, private_length)] {
        if offset == 0 {
            continue;
        }
        if offset != end.next_multiple_of(4) {
            return Err(Refused);
        }
        end = offset + length;
    }
    if end > data.len() || end.next_multiple_of(4) != data.len().next_multiple_of(4) {
        return Err(Refused);
    }
    tables(data, &entries, file.offset(), true)
}

fn woff2(data: &[u8]) -> Result<Vec<u8>, Refused> {
    let size = data.get(16..20).and_then(|size| size.first_chunk());
    let size = u32::from_be_bytes(*size.ok_or(Refused)?) as usize;
    if size < data.len() || size > MOST_UNPACKED_BYTES {
        return Err(Refused);
    }
    // It must not take the page with it if there is a mistake in it.
    let font = catch_unwind(|| wuff::decompress_woff2(data))
        .ok()
        .and_then(Result::ok)
        .filter(|font| font.len() <= size)
        .ok_or(Refused)?;
    match font.first_chunk() {
        Some(b"ttcf") => collection(&font),
        Some(_) => single(&font, 0),
        None => Err(Refused),
    }
}

/// Checks where the tables are and unpacks them.
fn tables(
    data: &[u8],
    entries: &[Entry],
    header_end: usize,
    is_woff: bool,
) -> Result<Vec<u8>, Refused> {
    let mut unpacked_length = 0;
    let mut edges = Vec::with_capacity(2 * entries.len());
    for entry in entries {
        let end = entry.offset + entry.length;
        let padded_end = if is_woff {
            end.next_multiple_of(4)
        } else {
            end
        };
        if entry.offset % 4 != 0
            || entry.offset < header_end
            || entry.length == 0
            || entry.unpacked_length < entry.length
            || padded_end > data.len()
        {
            return Err(Refused);
        }
        if entry.unpacked_length > entry.length {
            unpacked_length += entry.unpacked_length;
            if entry.unpacked_length > MOST_UNPACKED_BYTES_OF_TABLE
                || unpacked_length > MOST_UNPACKED_BYTES
            {
                return Err(Refused);
            }
        }
        edges.push((entry.offset, end));
    }
    edges.sort_unstable();
    if edges.windows(2).any(|pair| pair[1].0 < pair[0].1) {
        return Err(Refused);
    }

    let mut tables = BTreeMap::new();
    for entry in entries {
        if !is_known(entry.tag) {
            continue;
        }
        let bytes = &data[entry.offset..entry.offset + entry.length];
        let table = if entry.unpacked_length > entry.length {
            Cow::Owned(unpack(bytes, entry.unpacked_length)?)
        } else {
            Cow::Borrowed(bytes)
        };
        tables.insert(entry.tag, table);
    }
    font(&tables)
}

fn unpack(data: &[u8], length: usize) -> Result<Vec<u8>, Refused> {
    let mut table = Vec::with_capacity(length);
    let mut stream = Decompress::new(true);
    let status = stream.decompress_vec(data, &mut table, FlushDecompress::Finish);
    match status {
        Ok(Status::StreamEnd) if table.len() == length => Ok(table),
        _ => Err(Refused),
    }
}

/// All other tables are left out, such as those of Graphite and bitmaps.
fn is_known(tag: u32) -> bool {
    matches!(
        &tag.to_be_bytes(),
        b"maxp"
            | b"head"
            | b"OS/2"
            | b"cmap"
            | b"hhea"
            | b"hmtx"
            | b"name"
            | b"post"
            | b"loca"
            | b"glyf"
            | b"CFF "
            | b"VDMX"
            | b"hdmx"
            | b"gasp"
            | b"cvt "
            | b"fpgm"
            | b"prep"
            | b"LTSH"
            | b"VORG"
            | b"kern"
            | b"fvar"
            | b"avar"
            | b"cvar"
            | b"gvar"
            | b"HVAR"
            | b"MVAR"
            | b"STAT"
            | b"VVAR"
            | b"CFF2"
            | b"CPAL"
            | b"COLR"
            | b"GDEF"
            | b"GPOS"
            | b"GSUB"
            | b"vhea"
            | b"vmtx"
            | b"MATH"
    )
}

/// The tables of the new font.
#[derive(Default)]
struct Output<'a>(BTreeMap<u32, Cow<'a, [u8]>>);

impl<'a> Output<'a> {
    fn add(&mut self, name: &[u8; 4], table: impl Into<Cow<'a, [u8]>>) {
        self.0.insert(tag(name), table.into());
    }

    fn write(&mut self, name: &[u8; 4], write: impl FnOnce(&mut Vec<u8>)) {
        let mut table = Vec::new();
        write(&mut table);
        self.add(name, table);
    }

    /// Adds a table that the font can do without.
    fn add_optional<T: Into<Cow<'a, [u8]>>>(
        &mut self,
        name: &[u8; 4],
        table: Result<T, Failure>,
        facts: &mut Facts,
    ) -> Result<(), Refused> {
        match table {
            Ok(table) => self.add(name, table),
            Err(Failure::Font) => return Err(Refused),
            Err(Failure::Table) => {}
            Err(Failure::Variations) => {
                for name in [
                    b"avar", b"cvar", b"fvar", b"gvar", b"HVAR", b"MVAR", b"STAT", b"VVAR",
                ] {
                    self.0.remove(&tag(name));
                }
                facts.axes = None;
            }
        }
        Ok(())
    }
}

/// Checks all tables. The order matters, since they are also checked against each other.
fn font(tables: &BTreeMap<u32, Cow<[u8]>>) -> Result<Vec<u8>, Refused> {
    let optional = |name: &[u8; 4]| tables.get(&tag(name)).map(|table| &**table);
    let required = |name: &[u8; 4]| optional(name).ok_or(Refused);
    let mut out = Output::default();

    let mut maxp = Maxp::parse(required(b"maxp")?)?;
    let glyphs = maxp.glyphs;
    let mut head = Head::parse(required(b"head")?)?;
    let mut os2 = Os2::parse(required(b"OS/2")?, &mut head)?;
    let cmap = Cmap::parse(required(b"cmap")?, glyphs, &mut os2)?;
    let hhea = LineHeader::parse_horizontal(required(b"hhea")?, &head, glyphs)?;
    out.add(b"hmtx", hhea.advances(required(b"hmtx")?, glyphs)?);
    out.write(b"hhea", |out| hhea.write(out));
    out.write(b"cmap", |out| cmap.write(out));
    out.write(b"OS/2", |out| os2.write(out));
    let name = Name::parse(required(b"name")?)?;
    let mut name_table = Vec::new();
    name.write(&mut name_table)?;
    out.add(b"name", name_table);
    let post = Post::parse(required(b"post")?, glyphs)?;
    let mut facts = Facts {
        glyphs: Some(glyphs),
        axes: None,
        mark_sets: None,
        palette_entries: None,
        name_ids: Some(name.ids.clone()),
    };

    let mut offsets = optional(b"loca")
        .map(|loca| glyf::offsets(loca, glyphs, head.has_long_offsets))
        .transpose()?;
    let mut outlines = None;
    if let Some(glyf) = optional(b"glyf") {
        let offsets = offsets.as_mut().ok_or(Refused)?;
        let glyf = glyf::glyf(glyf, offsets, &mut maxp, name.is_tricky())?;
        // Short offsets are half as large.
        if offsets.last().is_some_and(|end| *end >= 2 * 0xffff) {
            head.has_long_offsets = true;
        }
        let mut loca = Vec::new();
        glyf::write_offsets(offsets, head.has_long_offsets, &mut loca);
        outlines = Some((glyf, loca));
    }
    let is_true_type = outlines.is_some();
    let cff = optional(b"CFF ");
    if let Some(cff) = cff {
        cff::parse(cff, &facts)?;
    }

    // These are only for TrueType, but must be valid in any case.
    let mut hinting = Output::default();
    if let Some(table) = optional(b"VDMX") {
        let table = device::vdmx(table).map_err(|_| Failure::Table);
        hinting.add_optional(b"VDMX", table, &mut facts)?;
    }
    if let Some(table) = optional(b"hdmx") {
        hinting.add_optional(b"hdmx", device::hdmx(table, &head, glyphs), &mut facts)?;
    }
    if let Some(table) = optional(b"gasp") {
        out.add_optional(b"gasp", device::gasp(table), &mut facts)?;
    }
    if let Some(table) = optional(b"cvt ") {
        hinting.add(b"cvt ", device::control_values(table)?);
    }
    for name in [b"fpgm", b"prep"] {
        if let Some(table) = optional(name) {
            hinting.add(name, device::program(table)?);
        }
    }
    if let Some(table) = optional(b"LTSH") {
        hinting.add_optional(b"LTSH", device::ltsh(table, glyphs), &mut facts)?;
    }
    let origins = optional(b"VORG").map(metrics::vertical_origins);
    if origins == Some(Err(Failure::Font)) {
        return Err(Refused);
    }
    if let Some(table) = optional(b"kern") {
        hinting.add_optional(b"kern", kern::kern(table), &mut facts)?;
    }

    let variations = |_| Failure::Variations;
    if let Some(table) = optional(b"fvar") {
        let fvar = variable::fvar(table).map_err(variations);
        facts.axes = fvar.as_ref().ok().map(|fvar| fvar.axes);
        out.add_optional(b"fvar", fvar.map(|fvar| fvar.table), &mut facts)?;
    }
    if let Some(table) = optional(b"avar") {
        out.add_optional(b"avar", variable::avar(table, &facts), &mut facts)?;
    }
    if let Some(table) = optional(b"cvar") {
        let result = variable::cvar(table, facts.axes);
        out.add_optional(b"cvar", result.map(|()| table), &mut facts)?;
    }
    if let Some(table) = optional(b"gvar") {
        let result = variable::gvar(table, facts.axes, glyphs).map_err(variations);
        out.add_optional(b"gvar", result.map(|()| table), &mut facts)?;
    }
    if let Some(table) = optional(b"HVAR") {
        let result = variable::metrics(table, &facts, 3).map_err(variations);
        out.add_optional(b"HVAR", result.map(|()| table), &mut facts)?;
    }
    if let Some(table) = optional(b"MVAR") {
        let result = variable::mvar(table, &facts).map_err(variations);
        out.add_optional(b"MVAR", result.map(|()| table), &mut facts)?;
    }
    if let Some(table) = optional(b"STAT") {
        let stat = stat::stat(table, &name).map_err(|_| Failure::Table);
        out.add_optional(b"STAT", stat, &mut facts)?;
    }
    if let Some(table) = optional(b"VVAR") {
        let result = variable::metrics(table, &facts, 4).map_err(variations);
        out.add_optional(b"VVAR", result.map(|()| table), &mut facts)?;
    }
    let cff2 = optional(b"CFF2");
    if let Some(cff2) = cff2 {
        cff::parse2(cff2, &facts)?;
    }

    if let Some(table) = optional(b"CPAL") {
        let cpal = cpal::parse(table, &facts)?;
        facts.palette_entries = Some(cpal.entries);
        out.add(b"CPAL", cpal.bytes);
    }
    if let Some(table) = optional(b"COLR") {
        colr::parse(table, &facts)?;
        out.add(b"COLR", table);
    }
    if let Some(table) = optional(b"GDEF") {
        facts.mark_sets = Some(gdef::parse(table, &facts)?);
        out.add(b"GDEF", table);
    }
    if let Some(table) = optional(b"GPOS") {
        gpos::parse(table, &facts)?;
        out.add(b"GPOS", table);
    }
    if let Some(table) = optional(b"GSUB") {
        gsub::parse(table, &facts)?;
        out.add(b"GSUB", table);
    }
    let vhea = optional(b"vhea")
        .map(|vhea| LineHeader::parse_vertical(vhea, &head, glyphs))
        .transpose()?;
    if let Some(table) = optional(b"vmtx") {
        let vhea = vhea.as_ref().ok_or(Refused)?;
        out.add(b"vmtx", vhea.advances(table, glyphs)?);
    }
    if let Some(vhea) = vhea {
        out.write(b"vhea", |out| vhea.write(out));
    }
    if let Some(table) = optional(b"MATH") {
        if math::parse(table, &facts)? {
            out.add(b"MATH", table);
        }
    }

    let version = if let Some((glyf, loca)) = outlines {
        if maxp.limits.is_none() {
            return Err(Refused);
        }
        out.add(b"glyf", glyf);
        out.add(b"loca", loca);
        out.0.append(&mut hinting.0);
        TRUE_TYPE
    } else if cff.is_some() || cff2.is_some() {
        maxp.limits = None;
        if let Some(cff) = cff {
            out.add(b"CFF ", cff);
            if let Some(Ok(origins)) = origins {
                out.add(b"VORG", origins);
            }
        }
        if let Some(cff2) = cff2 {
            out.add(b"CFF2", cff2);
        }
        OPEN_TYPE
    } else {
        return Err(Refused);
    };
    out.write(b"maxp", |out| maxp.write(out));
    out.write(b"head", |out| head.write(out));
    out.write(b"post", |out| {
        post.write(out, cff.is_some() && !is_true_type)
    });
    Ok(write_font(version, &out.0))
}

fn write_font(version: u32, tables: &BTreeMap<u32, Cow<[u8]>>) -> Vec<u8> {
    let count = tables.len() as u16;
    let search_range = 16 << log2(count);
    let header_length = 12 + 16 * tables.len();
    let padded = |table: &[u8]| table.len().next_multiple_of(4);
    let length: usize = tables.values().map(|table| padded(table)).sum();
    let mut font = Vec::with_capacity(header_length + length);
    font.put_u32(version);
    font.put_u16(count);
    font.put_u16(search_range);
    font.put_u16(log2(count));
    font.put_u16(16 * count - search_range);

    let mut offset = header_length;
    let mut head = 0;
    for (tag, table) in tables {
        if tag.to_be_bytes() == *b"head" {
            head = offset;
        }
        font.put_u32(*tag);
        font.put_u32(checksum(table));
        font.put_u32(offset as u32);
        font.put_u32(table.len() as u32);
        offset += padded(table);
    }
    for table in tables.values() {
        font.extend_from_slice(table);
        font.resize(font.len().next_multiple_of(4), 0);
    }
    let adjustment = 0xb1b0_afba_u32.wrapping_sub(checksum(&font));
    font[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    font
}

fn checksum(data: &[u8]) -> u32 {
    let (words, rest) = data.as_chunks::<4>();
    let mut last = [0; 4];
    last[..rest.len()].copy_from_slice(rest);
    words.iter().chain([&last]).fold(0, |sum: u32, word| {
        sum.wrapping_add(u32::from_be_bytes(*word))
    })
}
