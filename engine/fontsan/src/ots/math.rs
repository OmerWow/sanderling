//! `MATH` lays out formulas.

use super::facts::Facts;
use super::layout::{coverage, device, end};
use super::reader::{Checked, Reader, Work, ensure};

/// False if the font is fine without this table, which has to be dropped.
pub fn parse(data: &[u8], facts: &Facts) -> Checked<bool> {
    let glyphs = facts.glyphs()?;
    let work = Work::new();
    let mut table = Reader::limited(data, &work);
    if table.u32()? != 0x0001_0000 {
        return Ok(false);
    }
    let offsets = [table.u16()?, table.u16()?, table.u16()?];
    Ok(parts(table, offsets, glyphs).is_ok())
}

fn parts(table: Reader, [numbers, glyph_info, variants]: [u16; 3], glyphs: u16) -> Checked {
    let header = table.offset() as u64;
    constants(table.part(numbers, header)?)?;
    information(table.part(glyph_info, header)?, glyphs)?;
    variant_list(table.part(variants, header)?, glyphs)
}

/// A number, and corrections of it for some sizes.
fn value(table: &mut Reader) -> Checked {
    table.skip(2)?;
    let offset = table.u16()?;
    if offset != 0 {
        device(table.part(offset, 0u32)?)?;
    }
    Ok(())
}

fn constants(mut table: Reader) -> Checked {
    table.skip(4 * 2)?;
    for _ in 0..51 {
        value(&mut table)?;
    }
    table.skip(2)
}

fn information(mut table: Reader, glyphs: u16) -> Checked {
    let italics = table.u16()?;
    let accents = table.u16()?;
    let extended = table.u16()?;
    let kerning = table.u16()?;
    // Some fonts, such as STIX, leave parts out.
    for offset in [italics, accents] {
        if offset != 0 {
            values(table.part(offset, 8u32)?, glyphs)?;
        }
    }
    if extended != 0 {
        coverage(table.part(extended, 8u32)?, glyphs, 0)?;
    }
    if kerning != 0 {
        kern_list(table.part(kerning, 8u32)?, glyphs)?;
    }
    Ok(())
}

/// One number for each glyph that is covered.
fn values(mut table: Reader, glyphs: u16) -> Checked {
    let covered = table.u16()?;
    let count = table.u16()?;
    coverage(table.part(covered, end(4, 4, count)?)?, glyphs, count)?;
    for _ in 0..count {
        value(&mut table)?;
    }
    Ok(())
}

fn kern_list(mut table: Reader, glyphs: u16) -> Checked {
    let covered = table.u16()?;
    let count = table.u16()?;
    let first = end(4, 8, count)?;
    coverage(table.part(covered, first)?, glyphs, count)?;
    // One for each corner.
    for _ in 0..4 * u32::from(count) {
        let offset = table.u16()?;
        if offset != 0 {
            let mut kern = table.part(offset, first)?;
            // Heights, and one more kerning value than those.
            let heights = u32::from(kern.u16()?);
            for _ in 0..2 * heights + 1 {
                value(&mut kern)?;
            }
        }
    }
    Ok(())
}

fn variant_list(mut table: Reader, glyphs: u16) -> Checked {
    let _overlap = table.u16()?;
    let covered = [table.u16()?, table.u16()?];
    let counts = [table.u16()?, table.u16()?];
    let first = 10 + 2 * (u32::from(counts[0]) + u32::from(counts[1]));
    ensure(first <= 0xffff)?;
    for (covered, count) in covered.into_iter().zip(counts) {
        if count == 0 {
            continue;
        }
        coverage(table.part(covered, first)?, glyphs, count)?;
        for _ in 0..count {
            let offset = table.u16()?;
            construction(table.part(offset, first)?, glyphs)?;
        }
    }
    Ok(())
}

/// How a glyph gets larger: other glyphs, or some that are put together.
fn construction(mut table: Reader, glyphs: u16) -> Checked {
    let assembly = table.u16()?;
    let count = table.u16()?;
    let first = end(4, 4, count)?;
    if assembly != 0 {
        let mut assembly = table.part(assembly, first)?;
        value(&mut assembly)?;
        let parts = assembly.u16()?;
        end(6, 10, parts)?;
        for _ in 0..parts {
            ensure(assembly.u16()? < glyphs)?;
            assembly.skip(3 * 2)?;
            ensure(assembly.u16()? <= 1)?;
        }
    }
    for _ in 0..count {
        ensure(table.u16()? < glyphs)?;
        table.skip(2)?;
    }
    Ok(())
}
