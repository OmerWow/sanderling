//! Calls in tail position of strict functions, which are not to use up the stack: a function whose last deed was to call another has nothing left to do but
//! to give on what that gives.
//!
//! Such calls are made as all others, so that a trace of the stack has all callers and the way there costs nothing. Only when the stack is almost as deep as
//! it may be do the callers go that are done.
use alloc::vec::Vec;

use j8bytecode::{Insn, Op};

use crate::machine::MachineCtx;
use crate::{Executor, Frame, STACK_LIMIT, State};

/// When [`Executor::drop_done`] last found nothing to take away.
#[derive(Clone, Copy, Default)]
pub(crate) struct Looked {
    /// How many frames were below those of the execution, which tells it from others.
    outer: usize,
    /// How many frames there were.
    frames: usize,
    /// How often it need not look again while there are no more of them.
    rest: usize,
}

impl Executor<'_> {
    /// From how many frames on the callers that are done go. Machine code of merged functions adds some frames at once, without a look at this.
    pub(crate) const MANY: usize = STACK_LIMIT - 2 * MachineCtx::SPARE;

    /// Whether few more frames may be there than are.
    #[inline]
    pub(crate) fn at_the_end(st: &State<'_>) -> bool {
        st.level() >= Self::MANY
    }

    /// Whether the function of `f`, which waits for a call to give it register `ret`, only returns that.
    fn is_done(f: &Frame, ret: usize) -> bool {
        /// How many instructions there may be on the way to the return.
        const NEAR: usize = 8;
        // SAFETY: the code of a frame lives as long as that.
        let loaded = unsafe { f.loaded.get() };
        if !loaded.strict || loaded.generator || loaded.asynchronous || f.construct {
            return false;
        }
        let code = loaded.bytecode();
        let calls = |w: &Insn| matches!(w.op(), Some(Op::Call | Op::CallNamed | Op::CallGlobal | Op::CallSpread | Op::CallSpreadAmid | Op::CallArguments | Op::ApplyArguments));
        let catches = |at: usize| u32::try_from(at).is_ok_and(|at| code.handlers.iter().any(|h| h.start <= at && at < h.end));
        if !code.insns.get(f.insn).is_some_and(calls) || catches(f.insn) {
            return false;
        }
        let (mut at, mut holds) = (f.insn + 1, ret);
        for _ in 0..NEAR {
            let Some(w) = code.insns.get(at) else { return false };
            let step = match w.op() {
                Some(Op::Return) => return usize::from(w.a()) == holds,
                Some(Op::Mov) if usize::from(w.a()) == holds => {
                    holds = usize::from(w.d());
                    1
                }
                Some(Op::Jump) => i64::from(w.off()),
                Some(Op::JumpLong) => i64::from(w.imm32()),
                _ => return false,
            };
            let Some(next) = at.checked_add_signed(step as isize) else { return false };
            at = next;
        }
        false
    }

    /// Takes frames away that have nothing left to do: those right below the running one, or if that one's caller still has, all there are. The first one
    /// stays, which whoever began the execution may ask. Nothing but `st` may know where the frames and registers are.
    #[cold]
    #[inline(never)]
    pub(crate) fn drop_done(&self, st: &mut State<'_>) {
        /// A look at all frames is paid for by one in so many calls.
        const SHARE: usize = 8;
        const SAMPLE: usize = STACK_LIMIT / 16;
        /// So few frames are looked at each time: a callback made near the end does not make the execution around it forget what that found.
        const FEW: usize = 64;
        let looked = self.looked.get();
        let count = st.frames.len();
        let last = count - 1;
        let is_done = |i: usize| Self::is_done(&st.frames[i], st.frames[i + 1].ret);
        // There are no more frames than when nothing was found: a look at the last ones is enough then, unless the others are not the same any more. A few
        // of those, others each time, tell that well enough: there would have to be many to make a difference.
        let mut some = (1..last).skip(looked.rest % SAMPLE).step_by(SAMPLE);
        let is_known = looked.outer == st.outer && count <= looked.frames && looked.rest > 0 && !some.any(is_done);
        let lowest = if is_known { last.saturating_sub(2 * MachineCtx::SPARE).max(1) } else { 1 };
        // From the top down.
        let mut done = Vec::new();
        for i in (lowest..last).rev() {
            if is_done(i) {
                done.push(i);
            } else if !done.is_empty() {
                break;
            }
        }
        let Some(&first) = done.last() else {
            if count > FEW {
                self.looked.set(if is_known { Looked { rest: looked.rest - 1, ..looked } } else { Looked { outer: st.outer, frames: count, rest: count / SHARE } });
            }
            return;
        };
        // Those below the first one stay where they are.
        let headed = st.frames[first..].iter().map(|f| f.side).find(|&at| at != Frame::NO_HEADER);
        let (mut registers, mut side, mut kept) = (st.frames[first].base, headed.unwrap_or(st.side.len()), first);
        let mut ret = None;
        for i in first..=last {
            let mut f = st.frames[i];
            let above = &st.frames[i + 1..];
            // A call's window is in its caller's registers.
            let end = above.first().map_or(st.regs.len(), |next| next.base);
            let headed = f.side != Frame::NO_HEADER;
            let end_of_side = if headed { above.iter().map(|f| f.side).find(|&at| at != Frame::NO_HEADER).unwrap_or(st.side.len()) } else { 0 };
            if done.last() == Some(&i) {
                done.pop();
                ret = ret.or(Some(f.ret));
                continue;
            }
            st.regs.copy_within(f.base..end, registers);
            let base = core::mem::replace(&mut f.base, registers);
            registers += end - base;
            if headed {
                st.side.copy_within(f.side..end_of_side, side);
                let from = core::mem::replace(&mut f.side, side);
                side += end_of_side - from;
            }
            if let Some(ret) = ret.take() {
                f.ret = ret;
                f.note = Frame::SLOW;
            }
            st.frames[kept] = f;
            kept += 1;
        }
        st.regs.truncate(registers);
        st.side.truncate(side);
        st.frames.truncate(kept);
    }
}
