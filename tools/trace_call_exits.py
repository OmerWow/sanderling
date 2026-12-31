"""Count the outcomes of the compiled JS call helper in an unscored browser.

Record one of 24 outcomes per completed call. A subsample includes wall
time in the helper, which can include nested script execution. Never add
these times to the Speedometer results. No objects or source are logged.
"""
import gzip
import json
from pathlib import Path
import sys


EVENTS = (
    "forwarded", "twin", "native",
    "unwrapped_twin", "unwrapped_native", "js_entry",
    "primitive", "other_realm", "twin_fallback",
    "native_fallback", "other_object", "unprepared",
    "entry_rejected", "new", "interpreted_1_16",
    "interpreted_17_64", "interpreted_65_256", "interpreted_257_up",
    "waiting_1_16", "waiting_17_64", "waiting_65_256",
    "waiting_257_up", "made_no_entry", "never",
)


def summarize(path):
    counts = [[0] * 4 for _ in EVENTS]
    with (gzip.open(path, "rt", errors="replace") if path.suffix == ".gz" else path.open(errors="replace")) as f:
        for line in f:
            if not line.startswith("J8EXIT "):
                continue
            entries = json.loads(line.split(" ", 2)[2])
            assert len(entries) == 4 * len(counts) and sum(entries[::4]) == 4096
            for i, row in enumerate(counts):
                for j in range(3):
                    row[j] += entries[4*i+j]
                row[3] = max(row[3], entries[4*i+3])
    total = sum(row[0] for row in counts)
    assert total > 0 and counts[5][0] > 0
    print("category calls samples total_ns max_ns")
    for name, row in zip(EVENTS, counts, strict=True):
        print(name, *row)
    print("complete batches", total // 4096)


PROBE = """
// Only in the diagnostic checkout. Measure one call in 128 on average.
// Totals are inclusive. Script reentry may nest these timers.
std::thread_local! {
    static TICKER: Cell<u32> = const { Cell::new(1741) };
    static TALLIES: [Cell<u64>; 96] = const { [const { Cell::new(0) }; 96] };
    static EVENTS: Cell<u32> = const { Cell::new(0) };
}

struct CallSample(Option<std::time::Instant>);

impl CallSample {
    #[inline]
    fn start() -> Self {
        let next = TICKER.get().wrapping_mul(1664525).wrapping_add(1013904223);
        TICKER.set(next);
        Self((next >> 25 == 0).then(std::time::Instant::now))
    }

    #[inline]
    fn finish(self, outcome: usize, status: usize) -> usize {
        let elapsed = self.0.map(|start| start.elapsed().as_nanos() as u64);
        TALLIES.with(|data| {
            let i = outcome * 4;
            data[i].set(data[i].get() + 1);
            if let Some(ns) = elapsed {
                data[i + 1].set(data[i + 1].get() + 1);
                data[i + 2].set(data[i + 2].get() + ns);
                data[i + 3].set(data[i + 3].get().max(ns));
            }
            let n = EVENTS.get() + 1;
            EVENTS.set(n & 4095);
            if n == 4096 {
                let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros();
                let values: [u64; 96] = core::array::from_fn(|j| data[j].replace(0));
                std::eprintln!("J8EXIT {time} {values:?}");
            }
        });
        status
    }

    fn fallback<'scope>(exe: &Executor<'_>, a: &Scope<'scope, '_>, callee: j8framework::Value<'scope>) -> usize {
        let Some(o) = callee.as_object() else { return 6 };
        if o.get().owner() != a.mc.owner() { return 7; }
        let Some(closure) = o.closure() else {
            return match o.native() {
                Some(n) if n.twin.is_some() => 8,
                Some(_) => 9,
                None => 10,
            };
        };
        let loaded = exe.code(&closure);
        let Some(prepared) = loaded.prepared.get() else { return 11 };
        if prepared.heat.enter.get().is_some() { return 12; }
        let size = match loaded.bytecode().insns.len() {
            0..=16 => 0,
            17..=64 => 1,
            65..=256 => 2,
            _ => 3,
        };
        match &*prepared.heat.stage.borrow() {
            Stage::New => 13,
            Stage::Interpreted => 14 + size,
            Stage::Asked(_) => 18 + size,
            Stage::Made => 22,
            Stage::Never => 23,
        }
    }
}
"""


def change(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"Malformed site {old!r}")
    return text.replace(old, new)


def instrument():
    source = Path("js/crates/j8executor/src/machine.rs")
    text = source.read_text()
    i = text.index("fn machine_call[]")
    j = text.index("fn machine_construct[]", i)
    code = text[i:j]
    code = change(code, "let (win, mut argc, ret)", "let sample = CallSample::start();\n            let (win, mut argc, ret)")
    for index, expr in enumerate(["enter.0.get()", "enter.0.get()", "status", "enter.0.get()", "status", "enter.0.get()"]):
        needle = f"return {expr};"
        if needle not in code:
            raise ValueError("Missing call outcome")
        code = code.replace(needle, f"return sample.finish({index}, {expr});", 1)
    if "return status;" in code or "return enter." in code:
        raise ValueError("Unknown outcome")
    code = change(code, "Self::for_call(ctx, pc,", """let mut outcome = 10;
                let status = Self::for_call(ctx, pc,""")
    code = change(code, "Self::served(budget,", """outcome = CallSample::fallback(exe, a, callee);
                    Self::served(budget,""")
    code = change(code, "\n                })\n", "\n                });\n                sample.finish(outcome, status)\n")
    source.write_text(text[:i] + code + text[j:] + PROBE)


if __name__ == "__main__":
    if len(sys.argv) == 1:
        instrument()
    else:
        summarize(Path(sys.argv[1]))
