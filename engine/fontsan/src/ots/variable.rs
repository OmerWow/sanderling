//! Tables of variable fonts, apart from `STAT`.

use super::writer::Writer;
use super::{is_printable, variations, Facts, Failure, Reader, Refused, Work};

/// 1 as a normalized coordinate.
const ONE: i16 = 0x4000;

pub(crate) struct Fvar {
    pub(crate) axes: u16,
    pub(crate) table: Vec<u8>,
}

pub(crate) fn fvar(data: &[u8]) -> Result<Fvar, Refused> {
    const HEADER: u16 = 16;
    let mut table = Reader::new(data);
    let (major, _minor) = (table.u16()?, table.u16()?);
    let axes_offset = table.u16()?;
    table.skip(2)?;
    let (axes, axis_size) = (table.u16()?, table.u16()?);
    let (instances, instance_size) = (table.u16()?, table.u16()?);
    if major != 1 || axes_offset < HEADER || axes == 0 || axis_size != 20 {
        return Err(Refused);
    }
    let coordinates = 4 * u32::from(axes);
    if u32::from(instance_size) != coordinates + 4 && u32::from(instance_size) != coordinates + 6 {
        return Err(Refused);
    }

    let mut out = Vec::with_capacity(data.len());
    out.put_u16(1);
    out.put_u16(0);
    out.put_u16(HEADER);
    out.put_u16(2);
    out.put_u16(axes);
    out.put_u16(axis_size);
    out.put_u16(instances);
    out.put_u16(instance_size);

    table.seek(axes_offset.into());
    for _ in 0..axes {
        let tag = table.u32()?;
        let (min, default, max) = (table.i32()?, table.i32()?, table.i32()?);
        let (flags, name) = (table.u16()?, table.u16()?);
        if !is_printable(tag) || min > default || default > max {
            return Err(Refused);
        }
        out.put_u32(tag);
        out.put_i32(min);
        out.put_i32(default);
        out.put_i32(max);
        out.put_u16(flags & 1);
        out.put_u16(name);
    }
    let start = table.offset();
    table.skip(usize::from(instances) * usize::from(instance_size))?;
    out.extend_from_slice(&data[start..table.offset()]);
    Ok(Fvar { axes, table: out })
}

pub(crate) fn avar(data: &[u8], facts: &Facts) -> Result<Vec<u8>, Failure> {
    let parse = |axes: u16| -> Result<Vec<u8>, Refused> {
        let work = Work::new();
        let mut table = Reader::limited(data, &work);
        let (major, minor) = (table.u16()?, table.u16()?);
        let (reserved, count) = (table.u16()?, table.u16()?);
        if major > 2 || count != axes {
            return Err(Refused);
        }
        // Version 1 is written with zeros here, and others are kept as they are.
        if major != 1 && (minor != 0 || reserved != 0) {
            return Err(Refused);
        }
        for _ in 0..axes {
            let count = table.u16()?;
            let mut last: Option<(i16, i16)> = None;
            let mut required = 0;
            for _ in 0..count {
                let (from, to) = (table.i16()?, table.i16()?);
                if !(-ONE..=ONE).contains(&from) || !(-ONE..=ONE).contains(&to) {
                    return Err(Refused);
                }
                if last.is_some_and(|last| from <= last.0 || to < last.1) {
                    return Err(Refused);
                }
                if from == to && matches!(from, -0x4000 | 0 | 0x4000) {
                    required += 1;
                }
                last = Some((from, to));
            }
            if count > 0 && required != 3 {
                return Err(Refused);
            }
        }
        if major < 2 {
            let mut out = data[..table.offset()].to_vec();
            out[2..6].fill(0);
            return Ok(out);
        }

        let (index_map, store) = (table.u32()?, table.u32()?);
        let first = table.offset() as u64;
        if index_map != 0 {
            variations::delta_set_index_map(table.part(index_map, first)?)?;
        }
        if store != 0 {
            variations::item_store(table.part(store, first)?, facts)?;
        }
        Ok(data.to_vec())
    };
    // Without `fvar` nothing that varies can be used.
    parse(facts.axes.ok_or(Failure::Variations)?).map_err(|_| Failure::Table)
}

pub(crate) fn cvar(data: &[u8], axes: Option<u16>) -> Result<(), Failure> {
    let parse = |axes: u16| -> Result<(), Refused> {
        let mut table = Reader::new(data);
        let major = table.u16()?;
        table.skip(2)?;
        if major != 1 {
            return Err(Refused);
        }
        variations::variation_data(Reader::new(&data[table.offset()..]), axes.into(), 0)
    };
    parse(axes.ok_or(Failure::Variations)?).map_err(|_| Failure::Table)
}

pub(crate) fn gvar(data: &[u8], axes: Option<u16>, glyphs: u16) -> Result<(), Refused> {
    let axes = axes.ok_or(Refused)?;
    let work = Work::new();
    let mut table = Reader::limited(data, &work);
    let major = table.u16()?;
    table.skip(2)?;
    let (axis_count, shared_tuples) = (table.u16()?, usize::from(table.u16()?));
    let shared_offset = table.u32()? as usize;
    let (glyph_count, flags) = (table.u16()?, table.u16()?);
    let array_offset = table.u32()? as usize;
    if major != 1 || axis_count != axes || glyph_count != glyphs {
        return Err(Refused);
    }
    if shared_tuples > 0 {
        if shared_offset < table.offset() {
            return Err(Refused);
        }
        let shared = data.get(shared_offset..).ok_or(Refused)?;
        if shared.len() < 2 * shared_tuples * usize::from(axes) {
            return Err(Refused);
        }
    }
    if array_offset == 0 {
        return Ok(());
    }
    let array = data.get(array_offset..).ok_or(Refused)?;
    let mut last = None;
    for _ in 0..=glyphs {
        let offset = if flags & 1 != 0 {
            table.u32()? as usize
        } else {
            2 * usize::from(table.u16()?)
        };
        if let Some(last) = last.filter(|last| offset > *last) {
            // It may read into the data of the next glyphs.
            let glyph = array.get(last..).ok_or(Refused)?;
            let glyph = Reader::limited(glyph, &work);
            variations::variation_data(glyph, axes.into(), shared_tuples)?;
        }
        last = Some(offset);
    }
    Ok(())
}

/// `HVAR`, with three maps, and `VVAR`, with four.
pub(crate) fn metrics(data: &[u8], facts: &Facts, maps: usize) -> Result<(), Refused> {
    let work = Work::new();
    let mut table = Reader::limited(data, &work);
    let major = table.u16()?;
    table.skip(2)?;
    if major != 1 {
        return Err(Refused);
    }
    let store = table.u32()?;
    variations::item_store(table.part(store, 0_u32)?, facts)?;
    for _ in 0..maps {
        let map = table.u32()?;
        if map != 0 {
            variations::delta_set_index_map(table.part(map, 0_u32)?)?;
        }
    }
    Ok(())
}

pub(crate) fn mvar(data: &[u8], facts: &Facts) -> Result<(), Refused> {
    let work = Work::new();
    let mut table = Reader::limited(data, &work);
    let major = table.u16()?;
    table.skip(4)?;
    let (record_size, records) = (usize::from(table.u16()?), table.u16()?);
    let store = table.u16()?;
    if major != 1 {
        return Err(Refused);
    }
    if records == 0 {
        return Ok(());
    }
    if record_size < 8 {
        return Err(Refused);
    }
    variations::item_store(table.part(store, table.offset() as u64)?, facts)?;
    let mut last = 0;
    for _ in 0..records {
        let next = table.offset() + record_size;
        let tag = table.u32()?;
        table.skip(4)?;
        if tag <= last {
            return Err(Refused);
        }
        last = tag;
        table.seek(next);
    }
    Ok(())
}
