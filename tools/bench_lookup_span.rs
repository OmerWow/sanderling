// Only in an unscored diagnostic. The address for generated code comes
// from the thread entering J8, even when code was read from a cache.
use std::cell::Cell;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! {
    static COUNTS: [Cell<u64>; 32] = const { [const { Cell::new(0) }; 32] };
    static PHASE: Cell<(u8, u64)> = const { Cell::new((0, 0)) };
}

pub(crate) fn counters() -> *mut u64 {
    COUNTS.with(|c| c.as_ptr().cast_mut().cast::<u64>())
}

pub struct LookupSpan(u8);

fn change(next: u8) -> u8 {
    let end = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_micros() as u64;
    let (phase, start) = PHASE.replace((next, end));
    let counts: [u64; 32] = COUNTS.with(|c| std::array::from_fn(|i| c[i].replace(0)));
    if phase != 0 && counts.iter().any(|&x| x != 0) {
        let line = format!("LOOKUP_HITS {phase} {start} {end} {counts:?}\n");
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
    phase
}

impl LookupSpan {
    pub fn enter(phase: u8) -> Self {
        Self(change(phase))
    }
}

impl Drop for LookupSpan {
    fn drop(&mut self) {
        change(self.0);
    }
}
