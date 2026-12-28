use super::writer::Writer;
use super::{log2, Failure, Reader};

const PAIR_SIZE: u16 = 6;

pub(crate) fn kern(data: &[u8]) -> Result<Vec<u8>, Failure> {
    let mut table = Reader::new(data);
    let (version, count) = (table.u16()?, table.u16()?);
    if version > 0 || count == 0 {
        return Err(Failure::Table);
    }
    let mut kept = 0;
    let mut out = Vec::with_capacity(data.len());
    out.put_u16(version);
    out.put_u16(0);
    for _ in 0..count {
        let start = table.offset();
        let (version, length) = (table.u16()?, table.u16()?);
        if version > 0 {
            continue;
        }
        if start + usize::from(length) > data.len() {
            return Err(Failure::Font);
        }
        let coverage = table.u16()?;
        // Only horizontal text.
        if coverage & 1 == 0 {
            continue;
        }
        if coverage & 0xf0 != 0 {
            return Err(Failure::Table);
        }
        if coverage >> 8 != 0 {
            continue;
        }
        let pairs = table.u16()?;
        table.skip(2)?;
        let entry_selector = table.u16()?;
        table.skip(2)?;
        // Some fonts have more pairs than the length has room for.
        if pairs == 0 || pairs > (65536 / u32::from(PAIR_SIZE)) as u16 {
            return Err(Failure::Table);
        }
        if entry_selector != log2(pairs) {
            return Err(Failure::Font);
        }
        let first = table.offset();
        let mut last = None;
        for _ in 0..pairs {
            let pair = table.u32()?;
            table.skip(2)?;
            if last.is_some_and(|last| pair <= last) {
                return Err(Failure::Table);
            }
            last = Some(pair);
        }

        let length = 14 + PAIR_SIZE as usize * usize::from(pairs);
        let search_range = PAIR_SIZE << entry_selector;
        out.put_u16(version);
        out.put_u16(length.try_into().map_err(|_| Failure::Font)?);
        out.put_u16(coverage);
        out.put_u16(pairs);
        out.put_u16(search_range);
        out.put_u16(entry_selector);
        out.put_u16((usize::from(PAIR_SIZE) * usize::from(pairs)) as u16 - search_range);
        out.extend_from_slice(&data[first..table.offset()]);
        kept += 1;
    }
    if kept == 0 {
        return Err(Failure::Table);
    }
    out[2..4].copy_from_slice(&u16::to_be_bytes(kept));
    Ok(out)
}
