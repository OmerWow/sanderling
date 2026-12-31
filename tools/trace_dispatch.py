"""Count dispatch decisions in a disposable build of J8. No JS values are logged.

The browser writes batches of 32768 events per thread. Events can overlap.
Incomplete final batches are omitted. Timings from this run are diagnostic only.
"""
import json
import sys
from pathlib import Path


EVENTS = (
    "plain", "named", "native", "answer",
    "quick", "no_method", "same_realm_closure", "lazy",
    "unprepared", "box_this", "class", "arguments",
    "capacity", "stack_or_profiler", "tier", "missing_feedback",
    "initial", "different", "several", "saturated",
    "untracked", "matched", "entered", "generic_call",
    "generic_named", "machine_helper", "machine_enter", "machine_fallback",
    "non_plain", "other_hit", "other_miss", "local",
    "prototype",
)


def summarize(path):
    totals = dict.fromkeys(EVENTS, 0)
    for line in path.read_text(errors="replace").splitlines():
        if not line.startswith("J8DISPATCH "):
            continue
        values = json.loads(line.split(" ", 2)[2])
        assert sum(values) == 32768
        for name, n in zip(EVENTS, values, strict=True):
            totals[name] += n
    assert totals["entered"] and totals["machine_helper"]
    print(json.dumps(totals, indent=2))


def change(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"Missing or ambiguous site {old!r}")
    return text.replace(old, new)


def section(source, start, end):
    i = source.index(start)
    j = source.index(end, i)
    return source[:i], source[i:j], source[j:]


def instrument():
    directory = Path("js/crates/j8executor/src")
    lib = directory / "lib.rs"
    before, code, after = section(lib.read_text(), "fn call_short<", "fn answer_short<")
    for site, event in [
        ("let Some(code) = closure.code else {", "lazy"),
        ("let Some(own) = loaded.prepared.get() else {", "unprepared"),
    ]:
        code = change(code, site, site + " tally(@" + event + ");")
    code = change(code, "let Some(code)", "tally(@same_realm_closure); let Some(code)")
    code = change(code, "        } else {\n            return false;", "        } else {\n            tally(@box_this); return false;")
    code = change(code, "!self.stays_cold(own) {", """!self.stays_cold(own) {
            tally(if loaded.class_constructor { @class } else if own.keeps_args { @arguments }
                else if !room { @capacity } else if Self::at_the_end(st) || a.profiler.is_enabled() { @stack_or_profiler }
                else { @tier });""")
    code = change(code, """            if !seen.is_some_and(|seen| seen.again(closure.func)) {
                return false;
            }
        }""", """            if !seen.is_some_and(|seen| seen.again(closure.func)) {
                tally(match seen.map(|seen| seen.seen()) {
                    None => @missing_feedback,
                    Some(CallSeen::None) => @initial,
                    Some(CallSeen::Many) if seen.unwrap().targets().any(|(f, bound)| !bound && f == closure.func) => @several,
                    Some(CallSeen::Many) => @saturated,
                    _ => @different,
                });
                return false;
            }
            tally(@matched);
        } else { tally(@untracked); }
        tally(@entered);""")
    lib_text = before + code + after + """

fn tally(event: usize) {
    const COUNT: usize = @N;
    std::thread_local! {
        static COUNTERS: [Cell<u32>; COUNT] = const { [const { Cell::new(0) }; COUNT] };
        static SEEN: Cell<u32> = const { Cell::new(0) };
    }
    COUNTERS.with(|counters| {
        let n = &counters[event];
        n.set(n.get() + 1);
        let total = SEEN.get() + 1;
        SEEN.set(total & 32767);
        if total == 32768 {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros();
            let values: [u32; COUNT] = core::array::from_fn(|i| counters[i].replace(0));
            std::eprintln!("J8DISPATCH {now} {values:?}");
        }
    });
}
"""
    interp = directory / "interp.rs"
    text = interp.read_text()
    for instruction, short, slow in [("Call", "plain", "generic_call"), ("CallNamed", "named", "generic_named")]:
        site = "Op::" + instruction + " => {"
        text = change(text, site, site + " crate::tally(@" + slow + ");")
        site = "Op::" + instruction + " => Executor::callee_short"
        i = text.index(site)
        j = text.index(",\n", i)
        text = change(text, text[i:j], text[i:j].replace("=> ", "=> { crate::tally(@" + short + "); ") + " }")
    text = change(text, "let answered = match const", "crate::tally(@native); let answered = match const")
    text = change(text, "if answered {", "if answered { crate::tally(@answer);")
    text = change(text, "if native.quick.is_some() {", "if native.quick.is_some() { crate::tally(@quick);")
    text = change(text, "let done = match const", """if callee.is_none() && OP == Op::CallNamed.code() { crate::tally(@no_method); }
                let done = match const""")

    machine = directory / "machine.rs"
    first, code, last = section(machine.read_text(), "fn machine_call[]", "fn machine_construct[]")
    code = change(code, "let (win, mut argc, ret)", "crate::tally(@machine_helper); let (win, mut argc, ret)")
    code = change(code, "base + ret) {\n                    return enter", "base + ret) {\n                    crate::tally(@machine_enter); return enter")
    code = change(code, "Self::for_call(ctx, pc,", "crate::tally(@machine_fallback); Self::for_call(ctx, pc,")
    ic = directory / "ic.rs"
    a, near, b = section(ic.read_text(), "pub fn get_near<", "fn other_own<")
    near = change(near, "if !d.is_plain() {", "if !d.is_plain() { crate::tally(@non_plain);")
    near = change(near, "return self.other_own(d, shape);", """let result = self.other_own(d, shape);
            crate::tally(if result.is_some() { @other_hit } else { @other_miss });
            return result;""")
    near = change(near, "if depth == 0 {", "crate::tally(if depth == 0 { @local } else { @prototype }); if depth == 0 {")
    for file, data in [(lib, lib_text), (interp, text), (machine, first + code + last), (ic, a + near + b)]:
        for index, event in enumerate(EVENTS):
            data = data.replace("@" + event, str(index))
        file.write_text(data.replace("@N;", str(len(EVENTS)) + ";"))


if __name__ == "__main__":
    if len(sys.argv) == 1:
        instrument()
    else:
        summarize(Path(sys.argv[1]))
