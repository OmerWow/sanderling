"""Instrument one disposable checkout to follow the lifetime of J8 compile jobs.

Only the unscored diagnostic builds use these edits. IDs are process-local
sequence numbers. No source, page addresses, values or machine addresses
are logged.
"""
from pathlib import Path


def replace(text, before, after):
    if text.count(before) != 1:
        raise ValueError(f"Expected one occurrence of {before!r}")
    return text.replace(before, after)


source = Path("js/crates/j8executor/src/machine.rs")
src = source.read_text()
src = replace(src, "/// A function to compile, for any thread.", """
fn measure_job(event: &str, id: u64, fields: core::fmt::Arguments<'_>) {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros();
    std::eprintln!("J8JOB {} {id} {time} {event} {fields}", std::process::id());
}

/// A function to compile, for any thread.""")
src = replace(src, "pub struct MachineJob {", """pub struct MachineJob {
    pub trace_id: u64,""")
src = replace(src, "pub(crate) struct Heat {", """pub(crate) struct Heat {
    tracing: Cell<u64>,
    adopted: Cell<u64>,""")
src = replace(src, "Self { batched: Cell::new(0)", "Self { tracing: Cell::new(0), adopted: Cell::new(0), batched: Cell::new(0)")
src = replace(src, """if wrong || prepared.unrun().count() != heat.unrun.get() {
            self.ask(loaded, prepared);""", """if wrong || prepared.unrun().count() != heat.unrun.get() {
            self.ask(loaded, prepared, if wrong { "miss" } else { "coverage" });""")
src = replace(src, """if !callees.is_empty() || self.shelf_of(loaded).is_some() {
                    self.ask(loaded, prepared);""", """if !callees.is_empty() || self.shelf_of(loaded).is_some() {
                    self.ask(loaded, prepared, "sample");""")
src = replace(src, "self.ask(loaded, prepared);", 'self.ask(loaded, prepared, "first");')
src = replace(src, "fn ask(&self, loaded: &Loaded, prepared: &ExecutionData) {",
              "fn ask(&self, loaded: &Loaded, prepared: &ExecutionData, reason: &str) {")
src = replace(src, "let job = MachineJob { shelf:", """static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let trace_id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        heat.tracing.set(trace_id);
        let units = source.code.insns.len() + callees.iter().map(|c| c.source.code.insns.len()).sum::<usize>();
        measure_job("request", trace_id, format_args!("{reason} {} {} {} {units} {} {} {}",
            self.shelf_of(loaded).is_some() as u8, shelf.is_some() as u8, prepared.handlers.len(),
            callees.len(), heat.all.borrow().len(), prepared.loops.len()));
        let job = MachineJob { trace_id, shelf:""")
src = replace(src, """pub fn install(&self, machine: Option<Machine>) {
        let mut machine = Some(machine);""", """pub fn install(&self, machine: Option<Machine>) {
        measure_job("ready", self.trace_id, format_args!("{} {}", machine.is_some() as u8, self.is_wanted() as u8));
        let mut machine = Some(machine);""")
src = replace(src, """Some(Some(machine)) => {
                let entries = machine.entries""", """Some(Some(machine)) => {
                let id = heat.tracing.replace(0);
                measure_job("adopt", id, format_args!("{}", heat.looks.get()));
                heat.adopted.set(id);
                let entries = machine.entries""")
src = replace(src, """if heat.is_made() && matches!(*heat.stage.borrow(), Stage::Asked(_)) {""", """if heat.adopted.get() != 0 {
                measure_job("observed", heat.adopted.replace(0), format_args!("0"));
            }
            if heat.is_made() && matches!(*heat.stage.borrow(), Stage::Asked(_)) {""")
# Keep the same diagnostic event at each cache hit in both builds.
src = replace(src, """                prepared.record_calls(loaded.bytecode());
                heat.simple.set(true);""", """                prepared.record_calls(loaded.bytecode());
                std::eprintln!("J8PATH {} {} {}", prepared.handlers.len(), prepared.unrun().count(), heat.unrun.get());
                heat.simple.set(true);""")
source.write_text(src)

source = Path("js/crates/j8cranelift/src/lib.rs")
src = source.read_text()
src = replace(src, """let job: Job = Box::new(move |c: &mut Compiler, batch: &mut Batch| match job.is_wanted().then(|| c.script(isa, &job)).flatten() {""",
              """let job: Job = Box::new(move |c: &mut Compiler, batch: &mut Batch| match {
            let start = Instant::now();
            let wanted = job.is_wanted();
            let compiled = wanted.then(|| c.script(isa, &job)).flatten();
            let elapsed = start.elapsed().as_micros();
            let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros();
            let size = compiled.as_ref().map_or(0, |(code, _)| code.len());
            std::eprintln!("J8JOB {} {} {time} compiled {elapsed} {size} {}", std::process::id(), job.trace_id, wanted as u8);
            compiled
        } {""")
source.write_text(src)
