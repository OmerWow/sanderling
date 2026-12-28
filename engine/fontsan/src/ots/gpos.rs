//! `GPOS` moves glyphs, such as for kerning and for accents.

use super::facts::Facts;
use super::layout::{self, ANY_CLASS, Kind, Layout, class_definition, coverage, device, end};
use super::reader::{Checked, Reader, Refused, Work, ensure};

const KIND: Kind = Kind { types: 1..=9, extension: 9, subtable };

pub fn parse(data: &[u8], facts: &Facts) -> Checked {
    layout::parse(Reader::limited(data, &Work::new()), facts, &KIND)
}

fn subtable(layout: &Layout, table: Reader, kind: u16) -> Checked {
    match kind {
        1 => single(table, layout.glyphs()?),
        2 => pair(table, layout.glyphs()?),
        3 => cursive(table, layout.glyphs()?),
        4 | 6 => mark(table, layout.glyphs()?, anchor_array),
        5 => mark(table, layout.glyphs()?, |mut array, classes| {
            let count = array.u16()?;
            for _ in 0..count {
                let offset = array.u16()?;
                anchor_array(array.part(offset, 2u32)?, classes)?;
            }
            Ok(())
        }),
        7 => layout.context(table),
        8 => layout.chaining_context(table),
        9 => layout.extension(table),
        _ => Err(Refused),
    }
}

/// How much to move. The numbers can be anything.
fn value(table: &mut Reader, format: u16) -> Checked {
    table.skip(2 * (format & 0x0f).count_ones() as usize)?;
    for _ in 0..(format & 0xf0).count_ones() {
        let offset = table.u16()?;
        if offset != 0 {
            device(table.part(offset, 0u32)?)?;
        }
    }
    Ok(())
}

fn value_size(format: u16) -> u64 {
    2 * u64::from((format & 0xff).count_ones())
}

fn single(mut table: Reader, glyphs: u16) -> Checked {
    let format = table.u16()?;
    let covered = table.u16()?;
    let values = table.u16()?;
    let count = match format {
        1 => 1,
        2 => table.u16()?,
        _ => return Err(Refused),
    };
    for _ in 0..count {
        value(&mut table, values)?;
    }
    coverage(table.part(covered, table.offset() as u64)?, glyphs, 0)
}

fn pair(mut table: Reader, glyphs: u16) -> Checked {
    let format = table.u16()?;
    let covered = table.u16()?;
    let values = [table.u16()?, table.u16()?];
    coverage(table.part(covered, table.offset() as u64)?, glyphs, 0)?;
    match format {
        1 => {
            let count = table.u16()?;
            let first = end(10, 2, count)?;
            for _ in 0..count {
                let offset = table.u16()?;
                let mut set = table.part(offset, first)?;
                for _ in 0..set.u16()? {
                    ensure(set.u16()? < glyphs)?;
                    value(&mut set, values[0])?;
                    value(&mut set, values[1])?;
                }
            }
            Ok(())
        },
        2 => {
            let classes = [table.u16()?, table.u16()?];
            let count = u64::from(table.u16()?) * u64::from(table.u16()?);
            let sizes = values.map(value_size);
            let first = table.offset() as u64 + count * (sizes[0] + sizes[1]);
            for offset in classes {
                class_definition(table.part(offset, first)?, glyphs, ANY_CLASS)?;
            }
            // As in OTS. If only the first glyph moves, only the size of the values is checked.
            if sizes[1] != 0 {
                for _ in 0..count {
                    value(&mut table, values[0])?;
                    value(&mut table, values[1])?;
                }
            }
            Ok(())
        },
        _ => Err(Refused),
    }
}

fn cursive(mut table: Reader, glyphs: u16) -> Checked {
    let format = table.u16()?;
    let covered = table.u16()?;
    let count = table.u16()?;
    ensure(format == 1)?;
    let first = end(6, 2, count)?;
    for _ in 0..2 * u32::from(count) {
        let offset = table.u16()?;
        if offset != 0 {
            anchor(table.part(offset, first)?)?;
        }
    }
    coverage(table.part(covered, table.offset() as u64)?, glyphs, 0)
}

/// Puts marks on something, whose anchors `check` looks at.
fn mark(mut table: Reader, glyphs: u16, check: fn(Reader, u16) -> Checked) -> Checked {
    let format = table.u16()?;
    let covered = [table.u16()?, table.u16()?];
    let classes = table.u16()?;
    let marks = table.u16()?;
    let others = table.u16()?;
    ensure(format == 1)?;
    let header = table.offset() as u64;
    for offset in covered {
        coverage(table.part(offset, header)?, glyphs, 0)?;
    }
    mark_array(table.part(marks, header)?)?;
    check(table.part(others, header)?, classes)
}

fn mark_array(mut array: Reader) -> Checked {
    let count = array.u16()?;
    let first = end(2, 4, count)?;
    for _ in 0..count {
        let _class = array.u16()?;
        let offset = array.u16()?;
        anchor(array.part(offset, first)?)?;
    }
    Ok(())
}

fn anchor_array(mut array: Reader, classes: u16) -> Checked {
    let count = u64::from(array.u16()?) * u64::from(classes);
    let first = 2 + 2 * count;
    ensure(first <= 0xffff)?;
    for _ in 0..count {
        let offset = array.u16()?;
        if offset != 0 {
            anchor(array.part(offset, first)?)?;
        }
    }
    Ok(())
}

fn anchor(mut anchor: Reader) -> Checked {
    let format = anchor.u16()?;
    let _position = anchor.u32()?;
    match format {
        1 => Ok(()),
        // Any point of the outline.
        2 => anchor.skip(2),
        3 => {
            for _ in 0..2 {
                let offset = anchor.u16()?;
                if offset != 0 {
                    device(anchor.part(offset, 10u32)?)?;
                }
            }
            Ok(())
        },
        _ => Err(Refused),
    }
}
