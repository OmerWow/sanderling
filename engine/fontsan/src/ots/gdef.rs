//! `GDEF` sorts glyphs into letters, ligatures and marks.

use super::facts::Facts;
use super::layout::{ANY_CLASS, class_definition, coverage, device, end};
use super::reader::{Checked, Reader, Refused, Work, ensure};
use super::variations;

/// Gives how many sets of marks there are.
pub fn parse(data: &[u8], facts: &Facts) -> Checked<u16> {
    let glyphs = facts.glyphs()?;
    let work = Work::new();
    let mut table = Reader::limited(data, &work);
    let major = table.u16()?;
    let minor = table.u16()?;
    // There is no version 1.1.
    ensure(major == 1 && minor != 1)?;
    let classes = table.u16()?;
    let attachments = table.u16()?;
    let carets = table.u16()?;
    let mark_classes = table.u16()?;
    let mark_sets = if minor >= 2 { table.u16()? } else { 0 };
    let store = if minor >= 3 { table.u32()? } else { 0 };
    let header = table.offset() as u64;

    if classes != 0 {
        class_definition(table.part(classes, header)?, glyphs, 4)?;
    }
    if attachments != 0 {
        attachment_list(table.part(attachments, header)?, glyphs)?;
    }
    if carets != 0 {
        caret_list(table.part(carets, header)?, glyphs)?;
    }
    if mark_classes != 0 {
        class_definition(table.part(mark_classes, header)?, glyphs, ANY_CLASS)?;
    }
    let mut sets = 0;
    if mark_sets != 0 {
        sets = mark_set_list(table.part(mark_sets, header)?, glyphs)?;
    }
    if store != 0 {
        variations::item_store(table.part(store, header)?, facts)?;
    }
    Ok(sets)
}

fn attachment_list(mut list: Reader, glyphs: u16) -> Checked {
    let covered = list.u16()?;
    let count = list.u16()?;
    let first = end(4, 2, count)?;
    ensure(count <= glyphs)?;
    coverage(list.part(covered, first)?, glyphs, 0)?;
    for _ in 0..count {
        let offset = list.u16()?;
        let mut points = list.part(offset, first)?;
        let count = points.u16()?;
        ensure(count != 0)?;
        let mut last = 0;
        for _ in 0..count {
            let point = points.u16()?;
            ensure(last == 0 || last < point)?;
            last = point;
        }
    }
    Ok(())
}

/// Where the text cursor can go inside a ligature.
fn caret_list(mut list: Reader, glyphs: u16) -> Checked {
    let covered = list.u16()?;
    let count = list.u16()?;
    let first = end(4, 2, count)?;
    ensure(count <= glyphs)?;
    coverage(list.part(covered, first)?, glyphs, 0)?;
    for _ in 0..count {
        let offset = list.u16()?;
        let mut ligature = list.part(offset, first)?;
        let count = ligature.u16()?;
        ensure(count != 0)?;
        let first = 2 + 2 * u32::from(count);
        for _ in 0..count {
            let offset = ligature.u16()?;
            let mut caret = ligature.part(offset, first)?;
            let format = caret.u16()?;
            let _position = caret.u16()?;
            match format {
                1 | 2 => {},
                3 => {
                    let offset = caret.u16()?;
                    device(caret.part(offset, 1u32)?)?;
                },
                _ => return Err(Refused),
            }
        }
    }
    Ok(())
}

fn mark_set_list(mut list: Reader, glyphs: u16) -> Checked<u16> {
    let format = list.u16()?;
    let count = list.u16()?;
    ensure(format == 1)?;
    // The offsets have 32 bits, but OTS counts 16.
    let first = end(4, 2, count)?;
    for _ in 0..count {
        let offset = list.u32()?;
        coverage(list.part(offset, first)?, glyphs, 0)?;
    }
    Ok(count)
}
