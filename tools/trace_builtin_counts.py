"""Count entries to named J8 builtin functions in an unscored build.

Log static Rust source labels and counts. No JS names, arguments,
page content or machine addresses are collected. A partial batch
on each thread is omitted.
"""
from collections import Counter
import json
from pathlib import Path
import re
import sys


def summarize(path):
    labels = json.loads((path.parent / "labels.json").read_text())
    counts = Counter()
    for line in path.read_text(errors="replace").splitlines():
        if line.startswith("J8BUILTIN "):
            values = json.loads(line.split(" ", 2)[2])
            assert len(values) == len(labels) and sum(values) == 16384
            counts.update(dict(zip(labels, values, strict=True)))
    assert sum(counts.values()) > 0
    print("total events", sum(counts.values()))
    for key, value in counts.most_common(24):
        print("entries", key, value)
    for key, value in counts.items():
        if key.startswith("slice.") or key.startswith("array.slice."):
            print("slice-count", key, value)


PROBE = """
fn count_builtin(id: usize) {
    const LEN: usize = TOTAL_LABELS;
    std::thread_local! {
        static HITS: [std::cell::Cell<u32>; LEN] = const { [const { std::cell::Cell::new(0) }; LEN] };
        static EVENTS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    HITS.with(|hits| {
        hits[id].set(hits[id].get() + 1);
        let n = EVENTS.get() + 1;
        EVENTS.set(n & 16383);
        if n == 16384 {
            let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros();
            let values: [u32; LEN] = core::array::from_fn(|j| hits[j].replace(0));
            std::eprintln!("J8BUILTIN {time} {values:?}");
        }
    });
}
"""


def instrument():
    root = Path("js/crates/j8builtins/src")
    labels = ["slice.empty", "slice.1-4", "slice.5-16", "slice.17-64", "slice.65-256", "slice.257+"]
    header = re.compile(
        r"^    (?:pub(?:\(crate\))? )?fn (\w+)<'scope>\([^\n]*&\[Value<'scope>\]\) "
        r"-> (?:Result<Value<'scope>, Error>|Option<Value<'scope>>) \{$", re.MULTILINE
    )
    for file in sorted(root.glob("*.rs")):
        if file.stem == "lib":
            continue
        source = file.read_text()

        def count(match):
            index = len(labels)
            line = source.count("\n", 0, match.start()) + 1
            labels.append(f"{file.stem}.{match[1]}.{line}")
            return match[0] + f"\n        crate::count_builtin({index});"

        updated = header.sub(count, source)
        if file.stem == "array":
            start = updated.index("fn slice<'scope>")
            site = updated.index("let items = o.elements().copied(from, count);", start)
            updated = updated[:site] + """crate::count_builtin(match count {
                0 => 0, 1..=4 => 1, 5..=16 => 2, 17..=64 => 3, 65..=256 => 4, _ => 5,
            });
            """ + updated[site:]
        if updated != source:
            file.write_text(updated)
    assert any(label.startswith("array.slice.") for label in labels)
    lib = root / "lib.rs"
    lib.write_text(lib.read_text() + PROBE.replace("TOTAL_LABELS", str(len(labels))))
    Path("../results/labels.json").write_text(json.dumps(labels, indent=2))
    print("registered sites", len(labels))


if __name__ == "__main__":
    if len(sys.argv) == 1:
        instrument()
    else:
        summarize(Path(sys.argv[1]))
