"""Record anonymous argument counts and sampled time at the host bridge.

Only the diagnostic checkout is instrumented. Per-thread batches omit
the last incomplete batch. Time in native code includes reentrant calls.
"""
import gzip
import json
from pathlib import Path
import sys


def summarize(path):
    counts = [[0] * 8 for _ in range(13)]
    with (gzip.open(path, "rt", errors="replace") if path.suffix == ".gz" else path.open(errors="replace")) as f:
        for line in f:
            if not line.startswith("J8HOST "):
                continue
            entries = json.loads(line.split(" ", 2)[2])
            assert len(entries) == 8 * len(counts) and sum(entries[::8]) == 4096
            for i, row in enumerate(counts):
                for j in range(7):
                    row[j] += entries[8*i+j]
                row[7] = max(row[7], entries[8*i+7])
    total = sum(row[0] for row in counts)
    assert total > 0
    print("kind argc calls reentrant other_realm samples setup_ns native_ns return_ns peak_native_ns")
    for i, row in enumerate(counts):
        label = "construct all" if i == 12 else ("metadata" if i < 6 else "other") + " " + ("5+" if i % 6 == 5 else str(i % 6))
        print(label, *row)
    print("complete batches", total // 4096)


PROBE = """
std::thread_local! {
    static HOST_TICKER: std::cell::Cell<u32> = const { std::cell::Cell::new(1741) };
    static HOST_COUNTS: [std::cell::Cell<u64>; 104] = const { [const { std::cell::Cell::new(0) }; 104] };
    static HOST_EVENTS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn host_start() -> Option<std::time::Instant> {
    let next = HOST_TICKER.get().wrapping_mul(1664525).wrapping_add(1013904223);
    HOST_TICKER.set(next);
    (next >> 25 == 0).then(std::time::Instant::now)
}

fn host_end(kind: usize, nested: bool, outside: bool, sampled: Option<std::time::Instant>, before: u64, after: u64) {
    let end = sampled.map(|t| t.elapsed().as_nanos() as u64);
    HOST_COUNTS.with(|data| {
        let i = kind * 8;
        data[i].set(data[i].get() + 1);
        data[i+1].set(data[i+1].get() + u64::from(nested));
        data[i+2].set(data[i+2].get() + u64::from(outside));
        if let Some(total) = end {
            let native = after.saturating_sub(before);
            data[i+3].set(data[i+3].get() + 1);
            data[i+4].set(data[i+4].get() + before);
            data[i+5].set(data[i+5].get() + native);
            data[i+6].set(data[i+6].get() + total.saturating_sub(after));
            data[i+7].set(data[i+7].get().max(native));
        }
        let n = HOST_EVENTS.get() + 1;
        HOST_EVENTS.set(n & 4095);
        if n == 4096 {
            let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros();
            let values: [u64; 104] = core::array::from_fn(|j| data[j].replace(0));
            std::eprintln!("J8HOST {time} {values:?}");
        }
    });
}
"""


def change(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"Missing site {old!r}")
    return text.replace(old, new)


def instrument():
    source = Path("js/servo/mozjs/src/engine/function.rs")
    text = source.read_text()
    i = text.index("fn call_native<")
    j = text.index("/// The parts of a native function", i)
    code = text[i:j]
    code = change(code, "let (a, callee, this, args) = unsafe", """let sample = host_start();
    let arity = args.len();
    let mut metadata = false;
    let (a, callee, this, args) = unsafe""")
    code = change(code, "[native, _]", "[native, info]")
    code = change(code, "        from_value(native)", """        metadata = !from_value(info).to_private().is_null();
        from_value(native)""")
    code = change(code, "    cx.frames.borrow_mut().push(frame);", """    let nested = !cx.frames.borrow().is_empty();
    cx.frames.borrow_mut().push(frame);
    let before = sample.map_or(0, |t| t.elapsed().as_nanos() as u64);""")
    code = change(code, "    cx.frames.borrow_mut().pop();", """    let after = sample.map_or(0, |t| t.elapsed().as_nanos() as u64);
    cx.frames.borrow_mut().pop();""")
    code = change(code, "    if ok {", "    let outcome = if ok {")
    code = change(code, "        Err(cx.failure())\n    }\n}", """        Err(cx.failure())
    };
    let kind = if construct { 12 } else { (if metadata { 0 } else { 6 }) + arity.min(5) };
    host_end(kind, nested, elsewhere, sample, before, after);
    outcome
}""")
    source.write_text(text[:i] + code + text[j:] + PROBE)


if __name__ == "__main__":
    if len(sys.argv) == 1:
        instrument()
    else:
        summarize(Path(sys.argv[1]))
