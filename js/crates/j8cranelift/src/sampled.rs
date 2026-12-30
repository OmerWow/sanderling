//! Only built for a local, unscored performance trace on the hosted Windows VM.
//! The observer reports an instruction kind and a tier, never code, page
//! content, pointers, operands or a function identity.
use std::collections::BTreeMap;
use std::sync::Mutex;

pub(crate) type Locations = Box<[(u32, u32, u32)]>;
struct Range {
    bytes: usize,
    tier: u32,
    locations: Locations,
}

static CODE: Mutex<BTreeMap<usize, Range>> = Mutex::new(BTreeMap::new());
const MAPPED: u32 = 1 << 30;
const UNKNOWN: u32 = 1 << 13;

pub(crate) fn install(start: usize, bytes: usize, reused: bool, again: bool, locations: Locations) {
    let tier = (u32::from(reused) << 14) | (u32::from(again) << 15);
    let mut all = CODE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    all.insert(start, Range { bytes, tier, locations });
}

pub(crate) fn retire(base: usize, size: usize) {
    let mut all = CODE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    while let Some((&key, _)) = all.range(base..base.saturating_add(size)).next() {
        all.remove(&key);
    }
}

// Only the observer calls this, after resuming the script thread.
pub fn classify_sample(pc: usize) -> Option<u32> {
    let all = CODE.try_lock().ok()?;
    let (&start, range) = all.range(..=pc).next_back()?;
    let offset = pc - start;
    if offset >= range.bytes {
        return None;
    }
    let offset = u32::try_from(offset).ok()?;
    let parts = &range.locations;
    let i = parts.partition_point(|(from, _, _)| *from <= offset);
    let label = i.checked_sub(1).and_then(|at| parts.get(at))
        .filter(|(_, end, _)| offset < *end)
        .map_or(UNKNOWN, |(_, _, label)| *label);
    Some(MAPPED | range.tier | label)
}
