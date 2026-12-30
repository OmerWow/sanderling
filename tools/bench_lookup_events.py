"""Add counters to an unscored hosted build. Never run on a normal checkout."""
from pathlib import Path
import os
import shutil
import sys

if sys.platform != "win32" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
    sys.exit("Use the hosted lookup diagnostic.")


def edit(file, changes):
    target = Path(file)
    code = target.read_text(encoding="utf8")
    for old, new in changes:
        assert code.count(old) == 1, (target, old)
        code = code.replace(old, new)
    target.write_text(code, encoding="utf8")


shutil.copyfile("tools/bench_lookup_span.rs", "js/crates/j8executor/src/lookup_probe.rs")

edit("js/crates/j8executor/src/lib.rs", [
    (r"""mod lookups;""",
     r"""mod lookups;
mod lookup_probe;
pub use lookup_probe::LookupSpan;"""),
])

edit("js/crates/j8executor/src/machine.rs", [
    (r"""    left: Option<Result<Flow<'static>, Error>>,""",
     r"""    left: Option<Result<Flow<'static>, Error>>,
    counters: *mut u64,"""),
    (r"""    pub const TICK: usize = core::mem::offset_of!(Self, tick);""",
     r"""    pub const COUNTERS: usize = core::mem::offset_of!(Self, counters);
    pub const TICK: usize = core::mem::offset_of!(Self, tick);"""),
    (r"""            tick: &raw mut budget.tick,""",
     r"""            counters: crate::lookup_probe::counters(),
            tick: &raw mut budget.tick,"""),
])

edit("js/servo/mozjs/src/lib.rs", [
    (r"""pub use j8::cranelift::keep as keep_machine_code;""",
     r"""pub use j8::cranelift::keep as keep_machine_code;
pub use j8::executor::LookupSpan;"""),
])

edit("engine/servo-script/dom/document/document.rs", [
    (r"""    pub(crate) fn run_the_animation_frame_callbacks(&self, cx: &mut CurrentRealm) {""",
     r"""    pub(crate) fn run_the_animation_frame_callbacks(&self, cx: &mut CurrentRealm) {
        let _counts = js::LookupSpan::enter(1);"""),
])

edit("engine/servo-script/event_loop/script_thread.rs", [
    (r"""            let _step = Step::new("microtasks");""",
     r"""            let _counts = js::LookupSpan::enter(2);
            let _step = Step::new("microtasks");"""),
])

edit("js/crates/j8cranelift/src/script.rs", [
    (r"""    marks: Marks,""",
     r"""    marks: Marks,
    probing: bool,"""),
    (r"""            marks: Marks::default(),""",
     r"""            marks: Marks::default(),
            probing: false,"""),
    (r"""    /// Goes on in a new block if `cond`, else to `other`.
    fn need(&mut self, cond: Value, other: Block) {""",
     r"""    // One row per operation. The totals never include keys, addresses or page content.
    fn hit(&mut self, cell: usize) {
        let row = usize::from(self.source.code.insns[self.pc].op() == Some(Op::CallNamed));
        let offset = (16 * row + cell) * 8;
        let counts = self.of_context(I64, MachineCtx::COUNTERS);
        let prev = self.load(I64, counts, offset);
        let next = self.b.ins().iadd_imm_s(prev, 1);
        self.store(next, counts, offset);
    }

    fn probe_need(&mut self, condition: Value, other: Block, cell: usize) {
        if !self.probing {
            return self.need(condition, other);
        }
        let (pass, fail) = (self.more(), self.cold());
        self.b.ins().brif(condition, pass, &[], fail, &[]);
        self.b.switch_to_block(fail);
        self.hit(cell);
        self.b.ins().jump(other, &[]);
        self.b.switch_to_block(pass);
    }

    /// Goes on in a new block if `cond`, else to `other`.
    fn need(&mut self, cond: Value, other: Block) {"""),
    (r"""    fn find(&mut self, x: usize, ask: Block) -> Value {""",
     r"""    fn find(&mut self, x: usize, ask: Block) -> Value {
        self.hit(0);
        if self.inner.is_none() && !self.source.trusts(self.pc) {
            self.hit(1);
        }"""),
    (r"""        let common = match self.source.hint(self.pc) {
            Hint::Export => self.export(word, other),""",
     r"""        self.probing = self.inner.is_none() && !self.source.trusts(self.pc)
            && matches!(self.source.hint(self.pc), Hint::Found { above: 0..=ABOVE, .. })
            && self.source.cache(self.pc).is_some();
        let common = match self.source.hint(self.pc) {
            Hint::Export => self.export(word, other),"""),
    (r"""        match common {
            Some(word) => self.b.ins().jump(found, &[BlockArg::Value(word)]),
            None => self.b.ins().jump(other, &[]),
        };
        // Objects of many shapes and strings come here.
        self.b.switch_to_block(other);""",
     r"""        self.probing &= common.is_some();
        match common {
            Some(word) => {
                if self.probing {
                    self.hit(2);
                    if matches!(self.source.hint(self.pc), Hint::Found { above: 0, .. }) { self.hit(12); }
                }
                self.b.ins().jump(found, &[BlockArg::Value(word)])
            }
            None => self.b.ins().jump(other, &[]),
        };
        // Objects of many shapes and strings come here.
        self.b.switch_to_block(other);
        if self.probing {
            self.hit(3);
            if matches!(self.source.hint(self.pc), Hint::Found { above: 0, .. }) { self.hit(13); }
        }"""),
    (r"""            // What comes next goes by it.
            self.has_tag(word, ValueTag::OBJECT, ask);
        }
        let word = self.find_or(word, ask);""",
     r"""            // What comes next goes by it.
            self.has_tag(word, ValueTag::OBJECT, ask);
        }
        let word = self.find_or(word, ask);
        self.probing = false;"""),
    (r"""        if let Some(word) = self.near(word, other) {
            self.b.ins().jump(found, &[BlockArg::Value(word)]);""",
     r"""        if self.probing { self.hit(8); }
        if let Some(word) = self.near(word, other) {
            if self.probing { self.hit(9); }
            self.b.ins().jump(found, &[BlockArg::Value(word)]);"""),
    (r"""        let word = self.find_far(word, ask);
        self.b.ins().jump(found, &[BlockArg::Value(word)]);""",
     r"""        if self.probing { self.hit(10); }
        let word = self.find_far(word, ask);
        if self.probing { self.hit(11); }
        self.b.ins().jump(found, &[BlockArg::Value(word)]);"""),
    (r"""        let (mut object, is) = self.address(x, if text { ValueTag::STRING } else { ValueTag::OBJECT });
        if let Some(is) = is {
            self.need(is, other);""",
     r"""        let (mut object, is) = self.address(x, if text { ValueTag::STRING } else { ValueTag::OBJECT });
        if let Some(is) = is {
            self.probe_need(is, other, 4);"""),
    (r"""                let same = self.b.ins().icmp_imm_s(IntCC::Equal, place, full);
                self.need(same, other);""",
     r"""                let same = self.b.ins().icmp_imm_s(IntCC::Equal, place, full);
                self.probe_need(same, other, 5);"""),
    (r"""            let same = self.b.ins().icmp(IntCC::Equal, shape, want);
            self.need(same, other);
        }
        if !self.seen(x).plain {""",
     r"""            let same = self.b.ins().icmp(IntCC::Equal, shape, want);
            self.probe_need(same, other, 6);
        }
        if !self.seen(x).plain {"""),
    (r"""        let at = self.property(x, other)?;
        let word = self.load(I64, at, 0);""",
     r"""        let at = self.property(x, other)?;
        if self.probing { self.hit(7); }
        let word = self.load(I64, at, 0);"""),
    (r"""            return self.find_or(word, ask);
        }
        let (other, found) = (self.cold(), self.block());""",
     r"""            if self.inner.is_none() && !self.source.trusts(self.pc) { self.hit(14); }
            return self.find_or(word, ask);
        }
        let (other, found) = (self.cold(), self.block());"""),
])
