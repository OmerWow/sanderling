//! What the tables for variable fonts have in common.

use super::facts::Facts;
use super::reader::{Checked, Reader, Refused, ensure};

/// 1.0 as a number with 14 bits after the point.
const ONE: i16 = 0x4000;

/// Gives how many regions each set of data uses.
pub fn item_store(mut store: Reader, facts: &Facts) -> Checked<Vec<u16>> {
    ensure(store.u16()? == 1)?;
    let regions = store.u32()? as usize;
    let count = store.u16()?;
    ensure(regions >= store.offset() + 4 * usize::from(count))?;
    let regions = region_list(store.part(regions as u64, 0u32)?, facts)?;
    (0..count)
        .map(|_| {
            let offset = store.u32()?;
            data(store.part(offset, 0u32)?, regions)
        })
        .collect()
}

fn region_list(mut list: Reader, facts: &Facts) -> Checked<u16> {
    let axes = list.u16()?;
    let regions = list.u16()?;
    if regions == 0 {
        return Ok(0);
    }
    ensure(facts.axes == Some(axes))?;
    for _ in 0..regions {
        for _ in 0..axes {
            let (start, peak, end) = (list.i16()?, list.i16()?, list.i16()?);
            ensure(start <= peak && peak <= end && start >= -ONE && end <= ONE)?;
            ensure(!(peak < 0 && end > 0 || peak > 0 && start < 0))?;
        }
    }
    Ok(regions)
}

fn data(mut data: Reader, regions: u16) -> Checked<u16> {
    let items = data.u16()?;
    let words = data.u16()?;
    let used = data.u16()?;
    let size = if words & 0x8000 != 0 { 2 } else { 1 };
    let words = words & 0x7fff;
    ensure(words <= used)?;
    for _ in 0..used {
        ensure(data.u16()? < regions)?;
    }
    let row = size * (u64::from(words) + u64::from(used));
    data.skip(usize::try_from(u64::from(items) * row).map_err(|_| Refused)?)?;
    Ok(used)
}

pub fn delta_set_index_map(mut map: Reader) -> Checked {
    let format = map.u16()?;
    let count = map.u16()?;
    let size = usize::from((format & 0x30) >> 4) + 1;
    map.skip(size * usize::from(count))
}

/// For `gvar` and `cvar`. What the packed numbers say is not looked at.
pub fn variation_data(mut data: Reader, axes: usize, shared_tuples: usize) -> Checked {
    const EMBEDDED_PEAK: u16 = 0x8000;
    const INTERMEDIATE_REGION: u16 = 0x4000;

    let count = data.u16()? & 0x0fff;
    let packed = data.u16()?;
    ensure(usize::from(packed) <= data.len())?;
    for _ in 0..count {
        let _size = data.u16()?;
        let index = data.u16()?;
        // A peak, and a start and an end. OTS means to refuse a start after its end too, but
        // compares only zeros, so such fonts have always passed.
        let tuples = usize::from(index & EMBEDDED_PEAK != 0) +
            2 * usize::from(index & INTERMEDIATE_REGION != 0);
        for _ in 0..tuples * axes {
            ensure((-ONE..=ONE).contains(&data.i16()?))?;
        }
        if index & EMBEDDED_PEAK == 0 {
            ensure(usize::from(index & 0x0fff) < shared_tuples)?;
        }
    }
    Ok(())
}
