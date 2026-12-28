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

    /// A small function with a single busy loop can repay compilation while the
    /// page is still loading. Don't promote a collection of short loops on sum
    /// alone. Limit the scan even for unusual generated scripts.
    pub(crate) fn promote(&self, threshold: u32, waits: u8, size: usize, loops: &[Cell<u32>]) -> bool {
        self.adaptive && threshold >= 100 && waits >= 2 && size <= 256 && loops.iter().take(8).any(|n| n.get() >= threshold.saturating_mul(2))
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
    fn one_loop_must_earn_early_compilation() {
        let policy = Policy { adaptive: true, trace: false };
        let counts = [Cell::new(799), Cell::new(799)];
        assert!(!policy.promote(400, 2, 256, &counts));
        counts[1].set(800);
        assert!(policy.promote(400, 2, 256, &counts));
        assert!(!policy.promote(400, 1, 256, &counts));
        assert!(!policy.promote(400, 2, 257, &counts));
        assert!(!policy.promote(400, 2, 32, &[]));
        assert!(!policy.promote(1, 2, 32, &counts));
        assert!(!Policy::default().promote(400, 2, 32, &counts));
    }
}
