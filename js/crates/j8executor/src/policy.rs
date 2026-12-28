//! Decisions at tier boundaries only. The interpreter already counts loop back edges.
use core::cell::Cell;
use std::io::Write;

#[derive(Default)]
pub(crate) struct Policy {
    adaptive: bool,
    trace: bool,
}

impl Policy {
    pub(crate) fn from_env() -> Self {
        Self { adaptive: std::env::var_os("J8_ADAPTIVE_JIT").is_none_or(|v| v != "0"), trace: std::env::var_os("J8_TRACE_JIT").is_some_and(|v| v == "1") }
    }

    const SMALL: usize = 32;

    /// For small functions the first tier can include direct callees. Keep
    /// the initial job bounded and avoid an extra round of profiling.
    pub(crate) fn combine(&self, threshold: u32, size: usize, loops: &[Cell<u32>]) -> bool {
        self.adaptive && threshold >= 100 && size <= Self::SMALL && loops.is_empty()
    }

    /// A small loop-free function gets hot only by repeated calls. Wait for
    /// a second hot interval before promoting it. For loops, keep using the
    /// back-edge counts so a collection of short loops cannot trigger this.
    pub(crate) fn promote(&self, threshold: u32, waits: u8, size: usize, loops: &[Cell<u32>]) -> bool {
        if loops.is_empty() {
            return waits >= 1 && self.combine(threshold, size, loops);
        }
        self.adaptive && threshold >= 100 && waits >= 2 && size <= 256 && loops.iter().take(8).any(|n| n.get() >= threshold.saturating_mul(2))
    }

    /// Leave compiler capacity for other functions if a single loop has
    /// already batched half this interval. Cap the delay for long-running loops.
    pub(crate) fn delay_batch(&self, threshold: u32, batched: u16, loops: &[Cell<u32>]) -> bool {
        self.adaptive && threshold >= 100 && u32::from(batched) >= threshold.div_ceil(2)
            && loops.len() == 1 && loops[0].get() < threshold.saturating_mul(64)
    }

    /// No script contents, URLs or identifiers. A closed diagnostic pipe is harmless.
    pub(crate) fn event(&self, event: &str, size: usize, waits: u8) {
        if self.trace {
            let _ = writeln!(std::io::stderr().lock(), "j8-jit {event} insns={size} waits={waits}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batching_only_delays_a_single_busy_loop_for_a_bounded_time() {
        let policy = Policy { adaptive: true, trace: false };
        let turns = [Cell::new(25_599)];
        assert!(policy.delay_batch(400, 200, &turns));
        assert!(!policy.delay_batch(400, 199, &turns));
        assert!(!policy.delay_batch(400, 400, &[]));
        assert!(!policy.delay_batch(400, 400, &[Cell::new(800), Cell::new(1)]));
        assert!(!policy.delay_batch(1, 1, &[Cell::new(1)]));
        assert!(!Policy::default().delay_batch(400, 400, &turns));
        turns[0].set(25_600);
        assert!(!policy.delay_batch(400, 400, &turns));
    }

    #[test]
    fn one_loop_must_earn_early_compilation() {
        let policy = Policy { adaptive: true, trace: false };
        let counts = [Cell::new(799), Cell::new(799)];
        assert!(!policy.promote(400, 2, 256, &counts));
        counts[1].set(800);
        assert!(policy.promote(400, 2, 256, &counts));
        assert!(!policy.promote(400, 1, 256, &counts));
        assert!(!policy.promote(400, 2, 257, &counts));
        assert!(!policy.promote(400, 0, 32, &[]));
        assert!(!policy.promote(400, 1, 32, &[Cell::new(0)]));
        assert!(!policy.promote(99, 1, 32, &[]));
        assert!(!policy.promote(400, 2, 33, &[]));
        assert!(policy.promote(400, 1, 32, &[]));
        assert!(!Policy::default().promote(400, 2, 32, &[]));
        assert!(!policy.promote(1, 2, 32, &counts));
        assert!(!Policy::default().promote(400, 2, 32, &counts));
    }
}
