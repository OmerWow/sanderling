//! `GSUB` replaces glyphs with others.

use super::facts::Facts;
use super::layout::{self, Kind, Layout, coverage, end};
use super::reader::{Checked, Reader, Refused, Work, ensure};

const KIND: Kind = Kind { types: 1..=8, extension: 7, subtable };

pub fn parse(data: &[u8], facts: &Facts) -> Checked {
    layout::parse(Reader::limited(data, &Work::new()), facts, &KIND)
}

fn subtable(layout: &Layout, table: Reader, kind: u16) -> Checked {
    match kind {
        1 => single(table, layout.glyphs()?),
        2 | 3 => sets(table, layout.glyphs()?, |mut set, glyphs| {
            let count = set.u16()?;
            ensure(count <= glyphs)?;
            existing(&mut set, count, glyphs)
        }),
        4 => sets(table, layout.glyphs()?, ligature_set),
        5 => layout.context(table),
        6 => layout.chaining_context(table),
        7 => layout.extension(table),
        8 => reverse_chaining(table, layout.glyphs()?),
        _ => Err(Refused),
    }
}

/// Glyphs that the font has to have.
fn existing(table: &mut Reader, count: u16, glyphs: u16) -> Checked {
    for _ in 0..count {
        ensure(table.u16()? < glyphs)?;
    }
    Ok(())
}

fn single(mut table: Reader, glyphs: u16) -> Checked {
    let format = table.u16()?;
    let covered = table.u16()?;
    match format {
        1 => ensure(table.i16()?.unsigned_abs() < glyphs)?,
        2 => {
            let count = table.u16()?;
            ensure(count <= glyphs)?;
            existing(&mut table, count, glyphs)?;
        },
        _ => return Err(Refused),
    }
    coverage(table.part(covered, table.offset() as u64)?, glyphs, 0)
}

/// One set of new glyphs for each that is covered.
fn sets(mut table: Reader, glyphs: u16, check: fn(Reader, u16) -> Checked) -> Checked {
    let format = table.u16()?;
    let covered = table.u16()?;
    let count = table.u16()?;
    ensure(format == 1)?;
    let first = end(6, 2, count)?;
    for _ in 0..count {
        let offset = table.u16()?;
        check(table.part(offset, first)?, glyphs)?;
    }
    coverage(table.part(covered, first)?, glyphs, 0)
}

fn ligature_set(mut set: Reader, glyphs: u16) -> Checked {
    let count = set.u16()?;
    let first = end(2, 2, count)?;
    for _ in 0..count {
        let offset = set.u16()?;
        let mut ligature = set.part(offset, first)?;
        ensure(ligature.u16()? < glyphs)?;
        let parts = ligature.u16()?;
        existing(&mut ligature, parts.checked_sub(1).ok_or(Refused)?, glyphs)?;
    }
    Ok(())
}

fn reverse_chaining(mut table: Reader, glyphs: u16) -> Checked {
    let whole = table;
    // OTS does not look at the format, and there is only one.
    let _format = table.u16()?;
    let covered = table.u16()?;
    let mut lists = [(whole, 0); 2];
    let mut total = 0;
    for list in &mut lists {
        let count = table.u16()?;
        *list = (table, count);
        table.skip(2 * usize::from(count))?;
        total += u32::from(count);
    }
    let count = table.u16()?;
    existing(&mut table, count, glyphs)?;
    let first = 10 + 2 * (total + u32::from(count));
    ensure(first <= 0xffff)?;
    coverage(whole.part(covered, first)?, glyphs, 0)?;
    for (mut offsets, count) in lists {
        for _ in 0..count {
            coverage(whole.part(offsets.u16()?, first)?, glyphs, 0)?;
        }
    }
    Ok(())
}
