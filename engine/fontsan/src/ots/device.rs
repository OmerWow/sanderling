//! Tables for drawing at certain sizes: `gasp`, `cvt `, `fpgm`, `prep`, `hdmx`, `LTSH`, `VDMX`.

use std::collections::BTreeSet;

use super::metrics::Head;
use super::writer::Writer;
use super::{Failure, Reader, Refused};

pub(crate) fn gasp(data: &[u8]) -> Result<Vec<u8>, Failure> {
    let mut table = Reader::new(data);
    let mut version = table.u16()?;
    let count = table.u16()?;
    if version > 1 || count == 0 {
        return Err(Failure::Table);
    }
    let mut ranges = Vec::with_capacity(4 * usize::from(count));
    let mut last = None;
    for index in 0..count {
        let max_ppem = table.u16()?;
        let mut behavior = table.u16()?;
        if last.is_some_and(|last| last >= max_ppem) {
            return Err(Failure::Table);
        }
        if index == count - 1 && max_ppem != 0xffff {
            return Err(Failure::Table);
        }
        last = Some(max_ppem);
        if behavior >> 8 != 0 {
            behavior &= 0xf;
        }
        if behavior >> 2 != 0 {
            version = 1;
        }
        ranges.put_u16(max_ppem);
        ranges.put_u16(behavior);
    }
    let mut out = Vec::with_capacity(4 + ranges.len());
    out.put_u16(version);
    out.put_u16(count);
    out.extend_from_slice(&ranges);
    Ok(out)
}

/// `fpgm` and `prep`. What the instructions do is up to the interpreter.
pub(crate) fn program(data: &[u8]) -> Result<&[u8], Refused> {
    if data.len() < 128 * 1024 {
        Ok(data)
    } else {
        Err(Refused)
    }
}

pub(crate) fn control_values(data: &[u8]) -> Result<&[u8], Refused> {
    if data.len() % 2 == 0 {
        program(data)
    } else {
        Err(Refused)
    }
}

pub(crate) fn hdmx(data: &[u8], head: &Head, glyphs: u16) -> Result<Vec<u8>, Failure> {
    if head.flags & 0x14 == 0 {
        return Err(Failure::Table);
    }
    let mut table = Reader::new(data);
    let (version, records, record_size) = (table.u16()?, table.i16()?, table.i32()?);
    let used = i32::from(glyphs) + 2;
    if version != 0 || records <= 0 || record_size < used {
        return Err(Failure::Table);
    }
    if record_size - used > 3 {
        return Err(Failure::Font);
    }
    let (used, record_size) = (used as usize, record_size as usize);
    let mut out = Vec::with_capacity(data.len());
    out.put_u16(version);
    out.put_i16(records);
    out.put_i32(record_size as i32);
    let mut last = None;
    for _ in 0..records {
        let start = table.offset();
        let size = table.u8()?;
        table.u8()?;
        if last.is_some_and(|last| size <= last) {
            return Err(Failure::Table);
        }
        last = Some(size);
        table.skip(record_size - 2)?;
        out.extend_from_slice(&data[start..start + used]);
        out.resize(out.len() + record_size - used, 0);
    }
    Ok(out)
}

pub(crate) fn ltsh(data: &[u8], glyphs: u16) -> Result<&[u8], Failure> {
    let mut table = Reader::new(data);
    let (version, count) = (table.u16()?, table.u16()?);
    if version != 0 || count != glyphs {
        return Err(Failure::Table);
    }
    table.skip(count.into())?;
    Ok(&data[..table.offset()])
}

pub(crate) fn vdmx(data: &[u8]) -> Result<Vec<u8>, Refused> {
    let mut table = Reader::new(data);
    let (version, records, ratios) = (table.u16()?, table.u16()?, table.u16()?);
    if version > 1 {
        return Err(Refused);
    }
    for index in 0..ratios {
        let (character_set, x) = (table.u8()?, table.u8()?);
        let (y_start, y_end) = (table.u8()?, table.u8()?);
        if character_set > 1 || y_start > y_end {
            return Err(Refused);
        }
        // Zeros mean all other ratios, and must come last.
        if index < ratios - 1 && (x, y_start, y_end) == (0, 0, 0) {
            return Err(Refused);
        }
    }
    let after_ratios = table.offset();
    let mut offsets = BTreeSet::new();
    for _ in 0..ratios {
        let offset = table.u16()?;
        if after_ratios + usize::from(offset) >= data.len() {
            return Err(Refused);
        }
        offsets.insert(offset);
    }
    let records = records.max(offsets.len() as u16);
    for _ in 0..records {
        let entries = table.u16()?;
        table.skip(2)?;
        let mut last = None;
        for _ in 0..entries {
            let (height, max, min) = (table.u16()?, table.i16()?, table.i16()?);
            if max < min || last.is_some_and(|last| last >= height) {
                return Err(Refused);
            }
            last = Some(height);
        }
    }
    let mut out = data[..table.offset()].to_vec();
    out[2..4].copy_from_slice(&records.to_be_bytes());
    Ok(out)
}
