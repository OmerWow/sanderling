"""Instrument a disposable 1eb38e59 checkout, or summarize a GEOMETRY31 log.

Run without arguments in source/ before an unscored build. Pass results/jobs.log
or results/jobs.log.gz to summarize. Keep ../results/labels.json with the log.
Rows are per-layout deltas. Their timestamps are flush times, unsuitable for
assigning individual walks to benchmark actions. Abrupt exit can lose a tail.
"""
from pathlib import Path
import gzip
import json
import re
import sys


FIELDS = [
    "queries", "dirty", "ensures", "walks", "visits", "ns", "closed",
    "no_extra", "same_query_only", "later_query", "later_before_stack",
    "extra_ensures", "later_ensures", "no_later_before_stack_ns",
    "no_later_before_stack_visits", "ended_by_teardown",
]


def summarize(path):
    schema = json.loads((path.parent / "labels.json").read_text())
    labels = schema["labels"]
    assert schema["fields"] == FIELDS
    rows = [[0] * len(FIELDS) for _ in labels]
    records = 0
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", errors="replace") as log:
        for line in log:
            if not line.startswith("GEOMETRY31 "):
                continue
            _, stamp, index, values = line.split(" ", 3)
            values = json.loads(values)
            assert int(stamp) > 0 and 0 <= int(index) < len(labels)
            assert len(values) == len(FIELDS) and all(type(v) is int and v >= 0 for v in values)
            row = rows[int(index)]
            for i, v in enumerate(values):
                row[i] += v
            records += 1
    total = [sum(col) for col in zip(*rows, strict=True)]
    assert records and total[3] and total[4] and total[5], "No full geometry walks recorded"
    print("GEOMETRY31 records", records)
    print("kind", *FIELDS, "unclosed")
    for label, row in sorted(zip(labels, rows, strict=True), key=lambda p: -p[1][5]) + [("all", total)]:
        if not any(row):
            continue
        q, dirty, ensures, walks, visits, ns, closed, once, same, later, early, extra, new, light_ns, light_visits, end = row
        assert dirty <= q and closed <= walks <= ensures and end <= closed
        assert once + same + later == closed and early <= later <= new <= extra
        assert light_ns <= ns and light_visits <= visits
        print(label, *row, walks - closed)
    print("Full walks %.3f ms, no later query before stacking %.3f ms" %
          (total[5] / 1e6, total[13] / 1e6))


PROBE = r"""
// Unscored per-layout counters. A walk stays open through clean ensures
// until invalidation, tree disposal or teardown, even across log flushes.
#[derive(Default)]
struct Geometry31 {
    rows: RefCell<[[u64; FIELD_COUNT]; LABEL_COUNT]>,
    current: Cell<(usize, u64)>,
    serial: Cell<u64>,
    closed: Cell<u64>,
    walk: Cell<Option<Geometry31Walk>>,
}

#[derive(Clone, Copy, Default)]
struct Geometry31Walk {
    origin: (usize, u64),
    visits: u64,
    ns: u64,
    extras: u64,
    later: u64,
    stacked: bool,
    later_before_stack: bool,
}

struct Geometry31Query<'a>(&'a Geometry31, (usize, u64));

impl Drop for Geometry31Query<'_> {
    fn drop(&mut self) {
        self.0.current.set(self.1);
    }
}

impl Geometry31 {
    fn enter(&self, kind: usize, dirty: bool) -> Geometry31Query<'_> {
        let serial = self.serial.get() + 1;
        self.serial.set(serial);
        if serial % 1024 == 0 {
            self.flush();
        }
        let row = &mut self.rows.borrow_mut()[kind];
        row[0] += 1;
        row[1] += dirty as u64;
        Geometry31Query(self, self.current.replace((kind, serial)))
    }

    fn clean(&self) {
        let current = self.current.get();
        self.rows.borrow_mut()[current.0][2] += 1;
        if let Some(mut walk) = self.walk.get() {
            walk.extras += 1;
            // Outside the tracked query methods, conservatively count a new use.
            if current.1 == 0 || current != walk.origin {
                walk.later += 1;
                walk.later_before_stack |= !walk.stacked;
            }
            self.walk.set(Some(walk));
        }
    }

    fn record(&self, visits: u64, ns: u64) {
        let origin = self.current.get();
        let row = &mut self.rows.borrow_mut()[origin.0];
        row[2] += 1;
        row[3] += 1;
        row[4] += visits;
        row[5] += ns;
        self.walk.set(Some(Geometry31Walk { origin, visits, ns, ..Default::default() }));
    }

    fn stacking(&self) {
        if let Some(mut walk) = self.walk.get() {
            walk.stacked = true;
            self.walk.set(Some(walk));
        }
    }

    fn finish(&self, teardown: bool) {
        let Some(walk) = self.walk.take() else { return };
        {
            let row = &mut self.rows.borrow_mut()[walk.origin.0];
            row[6] += 1;
            row[if walk.extras == 0 { 7 } else if walk.later == 0 { 8 } else { 9 }] += 1;
            row[10] += walk.later_before_stack as u64;
            row[11] += walk.extras;
            row[12] += walk.later;
            if !walk.later_before_stack {
                row[13] += walk.ns;
                row[14] += walk.visits;
            }
            row[15] += teardown as u64;
        }
        let closed = self.closed.get() + 1;
        self.closed.set(closed);
        if closed % 64 == 0 {
            self.flush();
        }
    }

    #[cold]
    fn flush(&self) {
        use std::io::Write;
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default().as_micros();
        for (id, row) in self.rows.borrow_mut().iter_mut().enumerate() {
            if row.iter().any(|&v| v != 0) {
                let line = format!("GEOMETRY31 {time} {id} {row:?}\n");
                let _ = std::io::stderr().lock().write_all(line.as_bytes());
                row.fill(0);
            }
        }
    }
}

impl Drop for Geometry31 {
    fn drop(&mut self) {
        self.finish(true);
        self.flush();
    }
}
"""


def instrument():
    engine = Path("engine")
    layout = engine / "servo-layout/layout_impl.rs"
    api = engine / "servo-layout-api/lib.rs"
    window = engine / "servo-script/dom/window/window.rs"
    html = engine / "servo-script/dom/html/htmlelement.rs"
    sources = {p: p.read_text(encoding="utf8") for p in (layout, api, window, html)}
    labels = ["outside_query"]

    def label(name):
        labels.append(name)
        return len(labels) - 1

    def edit(path, old, new, count=1):
        if sources[path].count(old) != count:
            raise ValueError(f"Unexpected source in {path} at {old!r}")
        sources[path] = sources[path].replace(old, new)

    # Preserve the normal reflow and pass only a static caller id into layout.
    calls = "window.offset_parent_query(cx, node)"
    assert sources[html].count(calls) == 5
    for name in ("GetOffsetParent", "OffsetTop", "OffsetLeft", "OffsetWidth", "OffsetHeight"):
        start = sources[html].index("    fn " + name + "(")
        end = sources[html].index("\n    }", start)
        body = sources[html][start:end]
        assert body.count(calls) == 1
        edit(html, body, body.replace(calls, f"window.offset_parent_query(cx, node, {label(name)})"))
    signature = "pub(crate) fn offset_parent_query(\n        &self,\n        cx: &mut JSContext,\n        node: &Node,"
    edit(window, signature, signature + "\n        geometry_kind: usize,")
    edit(window, ".query_offset_parent(node.to_trusted_node_address())",
         ".query_offset_parent(node.to_trusted_node_address(), geometry_kind)")
    for file in (api, layout):
        edit(file, "fn query_offset_parent(&self, node: TrustedNodeAddress)",
             "fn query_offset_parent(&self, node: TrustedNodeAddress, geometry_kind: usize)")

    def query(match):
        name = match[1]
        if name == "offset_parent":
            kind = "geometry_kind"
        elif name == "box_area":
            arms = []
            for area in ("Content", "Padding", "Border"):
                for exclude in ("false", "true"):
                    key = label("box_" + area.lower() + ("_local" if exclude == "true" else ""))
                    arms.append(f"(BoxAreaType::{area}, {exclude}) => {key},")
            kind = "match (area, exclude_transform_and_inline) { " + " ".join(arms) + " }"
        else:
            kind = str(label(name))
        return match[0] + f"\n        let _geometry31 = self.geometry31.enter({kind}, self.need_containing_block_calculation.get());"

    pattern = r"^    fn query_(\w+)\([^{};]*?\) -> [^{};]+ \{$"
    src = sources[layout]
    start = src.index("impl Layout for LayoutThread {")
    end = src.index("\nimpl LayoutThread {", start)
    part, n = re.subn(pattern, query, src[start:end], flags=re.MULTILINE)
    assert n == 19 and len(labels) <= 32 and len(set(labels)) == len(labels)
    sources[layout] = src[:start] + part + src[end:]
    edit(layout, "pub struct LayoutThread {", "pub struct LayoutThread {\n    geometry31: Geometry31,")
    edit(layout, "\n        LayoutThread {\n", "\n        LayoutThread {\n            geometry31: Geometry31::default(),\n")
    invalid = "self.need_containing_block_calculation.set(true);"
    edit(layout, invalid, "self.geometry31.finish(false);\n            " + invalid, 2)
    stacked = "self.need_containing_block_calculation.set(false);"
    edit(layout, stacked, "self.geometry31.stacking();\n        " + stacked)
    clear = "// Clear layout trees.\n        self.box_tree.borrow_mut().take();"
    edit(layout, clear, "self.geometry31.finish(true);\n        " + clear)
    clean = "if !self.need_containing_block_calculation.get() {\n            return;"
    edit(layout, clean, clean.replace("return;", "self.geometry31.clean();\n            return;"))
    walk = 'fragment_tree.as_ref().expect("missing fragment tree").find('
    edit(layout, walk, "let mut visits = 0u64;\n        let started = Instant::now();\n        " + walk)
    step = "fragment.set_cumulative_content_rect(content_rect);"
    edit(layout, step, "visits += 1;\n                " + step)
    done = "self.need_containing_block_calculation.set(false)\n"
    edit(layout, done, "self.geometry31.record(visits, started.elapsed().as_nanos() as u64);\n        " + done)
    sources[layout] += PROBE.replace("FIELD_COUNT", str(len(FIELDS))).replace("LABEL_COUNT", str(len(labels)))
    results = Path("../results")
    results.mkdir(exist_ok=True)
    for path, source in sources.items():
        path.write_text(source, encoding="utf8")
    (results / "labels.json").write_text(json.dumps({"labels": labels, "fields": FIELDS}, indent=2))
    print("registered geometry query kinds", len(labels))


if __name__ == "__main__":
    if len(sys.argv) == 1:
        instrument()
    else:
        summarize(Path(sys.argv[1]))
