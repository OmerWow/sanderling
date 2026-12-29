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
        self.adaptive && threshold >= 100 && size <= Self::SMALL && loops.len() <= 1
    }

    /// Collect targets from a small caller at the first hot interval so
    /// the loop and its callees can compile together. Scan only when the
    /// function is small enough and has no call feedback yet.
    pub(crate) fn promote(&self, threshold: u32, waits: u8, size: usize, loops: &[Cell<u32>], has_calls: impl FnOnce() -> bool) -> bool {
        if self.combine(threshold, size, loops) && ((loops.is_empty() && waits >= 1) || has_calls()) {
            return true;
        }
        self.adaptive && threshold >= 100 && waits >= 2 && size <= 256 && loops.iter().take(8).any(|n| n.get() >= threshold.saturating_mul(2))
    }

    /// Let the caller's job reach the compiler first. Each function has
    /// one counter, so more callers cannot reset this deadline.
    pub(crate) fn delay_helper(&self, threshold: u32, waits: u8, size: usize, loops: &[Cell<u32>], requested: bool) -> bool {
        let limit = if requested { 16 } else { 4 };
        waits < limit && loops.is_empty() && self.combine(threshold, size, loops)
    }

    /// A caller can only inline some call sites. If compiled code repeatedly
    /// falls back at entry, stop deferring the callee at its hot threshold.
    /// Limit the initial compile cost, and still collect normal call feedback.
    pub(crate) fn frequent_entry(&self, threshold: u32, size: usize, crossings: u8) -> bool {
        self.adaptive && threshold >= 100 && size <= 128 && u32::from(crossings) >= threshold.div_ceil(4)
    }

    /// An empty result also completes the job. Resolve it once instead
    /// of polling again after another interval in the interpreter.
    pub(crate) fn use_ready(&self, threshold: u32, stage: &crate::machine::Stage) -> bool {
        self.adaptive && threshold >= 100 && matches!(stage, crate::machine::Stage::Asked(job) if job.get().is_some())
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
    fn early_feedback_requires_a_small_caller() {
        let policy = Policy { adaptive: true, trace: false };
        let turns = [Cell::new(300)];
        assert!(policy.promote(400, 0, 32, &turns, || true));
        assert!(policy.promote(400, 0, 32, &[], || true));
        assert!(!policy.promote(400, 0, 32, &turns, || false));
        assert!(!policy.promote(400, 1, 32, &turns, || false));
        assert!(!policy.promote(400, 0, 33, &turns, || unreachable!()));
        assert!(!policy.promote(400, 1, 32, &[Cell::new(800), Cell::new(0)], || unreachable!()));
        assert!(!policy.promote(99, 1, 32, &turns, || unreachable!()));
        assert!(!Policy::default().promote(400, 1, 32, &turns, || unreachable!()));
    }

    #[test]
    fn callers_cannot_postpone_a_helper_indefinitely() {
        let policy = Policy { adaptive: true, trace: false };
        assert!(policy.delay_helper(400, 15, 32, &[], true));
        assert!(!policy.delay_helper(400, 16, 32, &[], true));
        assert!(!policy.delay_helper(400, 4, 32, &[], false));
        assert!(policy.delay_helper(400, 3, 32, &[], false));
        assert!(policy.combine(400, 32, &[Cell::new(900)]));
        assert!(!policy.combine(400, 32, &[Cell::new(900), Cell::new(0)]));
        assert!(!policy.delay_helper(400, 1, 33, &[], true));
        assert!(!policy.delay_helper(400, 1, 32, &[Cell::new(1000)], true));
        assert!(!policy.delay_helper(99, 1, 32, &[], true));
        assert!(!Policy::default().delay_helper(400, 1, 32, &[], true));
    }

    #[test]
    fn compiled_callers_have_to_miss_repeatedly() {
        let policy = Policy { adaptive: true, trace: false };
        assert!(!policy.frequent_entry(400, 128, 99));
        assert!(policy.frequent_entry(400, 128, 100));
        assert!(!policy.frequent_entry(400, 129, 250));
        assert!(!policy.frequent_entry(401, 128, 100));
        assert!(!policy.frequent_entry(99, 16, 100));
        assert!(!policy.frequent_entry(u32::MAX, 16, u8::MAX));
        assert!(!Policy::default().frequent_entry(400, 16, 100));
    }

    #[test]
    fn only_completed_jobs_skip_the_wait() {
        use crate::machine::Stage;
        let policy = Policy { adaptive: true, trace: false };
        let job = alloc::sync::Arc::new(j8lockfree::OnceBox::default());
        let stage = Stage::Asked(job.clone());
        assert!(!policy.use_ready(400, &Stage::Interpreted));
        assert!(!policy.use_ready(400, &stage));
        job.get_or_init(|| None);
        assert!(policy.use_ready(400, &stage));
        assert!(!policy.use_ready(99, &stage));
        assert!(!Policy::default().use_ready(400, &stage));
    }

    #[test]
    fn one_loop_must_earn_early_compilation() {
        let policy = Policy { adaptive: true, trace: false };
        let counts = [Cell::new(799), Cell::new(799)];
        assert!(!policy.promote(400, 2, 256, &counts, || false));
        counts[1].set(800);
        assert!(policy.promote(400, 2, 256, &counts, || false));
        assert!(!policy.promote(400, 1, 256, &counts, || false));
        assert!(!policy.promote(400, 2, 257, &counts, || false));
        assert!(!policy.promote(400, 0, 32, &[], || false));
        assert!(!policy.promote(400, 1, 32, &[Cell::new(0)], || false));
        assert!(!policy.promote(99, 1, 32, &[], || false));
        assert!(!policy.promote(400, 2, 33, &[], || false));
        assert!(policy.promote(400, 1, 32, &[], || false));
        assert!(!Policy::default().promote(400, 2, 32, &[], || false));
        assert!(!policy.promote(1, 2, 32, &counts, || false));
        assert!(!Policy::default().promote(400, 2, 32, &counts, || false));
    }
}
