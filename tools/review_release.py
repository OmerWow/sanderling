"""Verify the paired Preview 23 tables, including the order of every timed run."""
import csv
from itertools import combinations, pairwise
import math
from pathlib import Path
import statistics


DOCS = Path(__file__).resolve().parents[1] / "docs"
WINDOWS = {
    "R": "6f2e32a83296f6afaf3416efe859d411d4eba61a464ddf26ca24dbea70b427e7",
    "A": "4e2453bf3ff6f1b05edfd7aae9198d0a69f464e35ff79c67875f20cb86271c79",
    "B": "28796b19439f6184bc5020806d799977c37a11cb51044ccea4cbcea7627f925c",
    "C": "c101cc5faaee91ddae113eb925369bdfd1cd81d1043d4678ae26aa590d777c0c",
}
LINUX = {
    "R": "bd904f75ba31c6380b5aa270880f0f6297a175bd2b7da692442d82d80c74d3d2",
    "J": "1b9ae5bc080047e227d0e4db5e06a40067706e55e687ee732f6ebe78bc1fddde",
    "T": "fc5f1ae400b591d4bb86db3fb5b1d5209d1f1e42fc08197cc14116048585f62d",
    "D": "426e197065da023ecb3cbf968a127845bd98c264c6edde2755589e505c3c9663",
    "S": "fc56f97663e3c4cd4120f7b95967bb9e35838dd435ccd20284baa343e57be08c",
    "L": "8f7e17c6dde0f2df00d29e23de1d539a270fac69519779ac5c81c05ed3f25770",
    "H": "97c1bad191eb1902758d981dc12f386eab16d0d272f2d51bd0886d4fd5ee168b",
}
LABELS = {"R": "Preview 23", "J": "PR 9 on 23", "T": "Six-bit tags", "A": "PR 9 on 22",
          "B": "PR 9 on 23", "C": "Six-bit tags", "D": "Depth", "S": "Depth and size",
          "L": "Later compile", "H": "Also shared"}
FIELDS = {"pricing": {"load_ms": "Pricing load", "calls": "Cold pricing call", "repeated": "Warmed calls"},
          "reports": {"load_ms": "Report load", "metrics": "Aggregation"}}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_rows(stem, run):
    with (DOCS / (stem + ".csv")).open(encoding="utf8", newline="") as f:
        rows = list(csv.DictReader(f))
    require(all(int(row["run"]) == run for row in rows), "Wrong job")
    return rows


def valid(times):
    return all(math.isfinite(x) and x > 0 for x in times)


def compare(lhs, rhs, *, times=False):
    changes = [math.log(a/b) for a, b in zip(lhs, rhs, strict=True)]
    if times:
        samples = [statistics.mean(z) for z in zip(changes[::2], changes[1::2], strict=True)]
    else:
        samples = changes
    n = len(samples)
    critical = {4: 3.182446, 6: 2.570582, 8: 2.364624, 12: 2.200985,
                18: 2.109816, 20: 2.093024, 30: 2.04523}[n]
    mean = statistics.mean(samples)
    radius = statistics.stdev(samples) * critical / math.sqrt(n)
    wins = sum((d < 0 if times else d > 0) for d in changes)
    interval = f"{math.expm1(mean - radius):+.2%} to {math.expm1(mean + radius):+.2%}"
    return f"{math.expm1(mean):+.2%}", interval, f"{wins}/{len(changes)}"


def check(stem, run, keys, rounds):
    windows = stem.startswith("windows")
    hashes = WINDOWS if windows else LINUX
    labels = LABELS
    page_counts = (("pricing", 40), ("reports", 24))
    if stem == "windows-tier23":
        hashes = {
            "R": WINDOWS["R"],
            "A": WINDOWS["B"],
            "B": "009747e8e7f8f918b65e7ae9553e7cfa1c97063330332966da3263ff02e12248",
            "C": "5ba550c80fdd7a58931a8a30701940e170d6e27f267f8a22ada44d34102a33d5",
        }
        labels = {**LABELS, "A": "PR 9 on 23", "B": "Depth", "C": "Depth and size"}
        page_counts = (("pricing", 60), ("reports", 36))
        names = dict(zip(keys, ("preview23", "inline23", "depth23", "size23"), strict=True))
    elif windows:
        names = dict(zip(keys, ("preview23", "inline22", "inline23", "byte23"), strict=True))
    else:
        names = {k: k for k in keys}
    viewport = (850, 650, 1) if windows else (1280, 900, 1)
    rows = read_rows(stem, run)
    size = len(keys)
    require(len(rows) == rounds * size, "Missing sessions")
    orders = []
    scores = {k: [] for k in keys}
    early = {k: [] for k in keys}
    late = {k: [] for k in keys}
    for i in range(rounds):
        group = rows[size*i:size*(i+1)]
        order = "".join(row["key"] for row in group)
        require(sorted(order) == sorted(keys), "Malformed round")
        orders.append(order)
        for j, row in enumerate(group):
            key = row["key"]
            require((int(row["round"]), int(row["position"])) == (i+1, j+1), "Order mismatch")
            require(tuple(int(row[f]) for f in ("width", "height", "scale")) == viewport, "Display changed")
            require(row["sha256"] == hashes[key], "Binary changed")
            values = [float(row[f"iteration_{n}"]) for n in range(1, 11)]
            score = statistics.mean(values)
            require(valid(values) and math.isclose(score, float(row["score"]), rel_tol=1e-12), "Bad score")
            scores[key].append(score)
            early[key].append(statistics.mean(values[:2]))
            late[key].append(statistics.mean(values[2:]))
    for column in zip(*orders):
        require(all(column.count(k) == rounds // size for k in keys), "Unbalanced positions")
    neighbors = [pair for order in orders for pair in pairwise(order)]
    for a in keys:
        for b in keys:
            if a != b:
                require(neighbors.count((a, b)) == rounds // size, "Unbalanced running order")

    nav = read_rows(stem + "-pages", run)
    require(len(nav) == size * sum(n for _, n in page_counts), "Missing navigations")
    timings = {}
    for page, n in page_counts:
        previous = []
        for i in range(n):
            group = [x for x in nav if x["page"] == page and int(x["round"]) == i]
            order = [x["build"] for x in group]
            require(sorted(order) == sorted(names.values()), "Bad navigation group")
            require(i % 2 == 0 or order == previous[::-1], "Missing reverse order")
            previous = order
            for field, label in FIELDS[page].items():
                times = timings.setdefault(label, {k: [] for k in keys})
                values = {x["build"]: float(x[field]) for x in group}
                require(valid(values.values()), "Invalid time")
                for key in keys:
                    times[key].append(values[names[key]])

    report = (DOCS / (stem + ".md")).read_text(encoding="utf8").splitlines()

    def verify(*values):
        line = "| " + " | ".join(values) + " |"
        require(report.count(line) == 1, f"Check {stem} against {line}")
        return line

    verify("Median", "", *(f"{statistics.median(scores[k]):.5f}" for k in keys))
    print(f"\n## {stem}\n")
    print("| Comparison | Score | 95% | Wins | First two | Last eight |")
    print("| --- | ---: | ---: | ---: | ---: | ---: |")
    for base, candidate in combinations(keys, 2):
        pair = labels[candidate] + " vs " + labels[base]
        parts = [compare(v[candidate], v[base])[0] for v in (early, late)]
        print(verify(pair, *compare(scores[candidate], scores[base]), *parts))
        for name, group in timings.items():
            verify(pair, name, *compare(group[candidate], group[base], times=True))


if __name__ == "__main__":
    check("windows-release23", 52843069765, "RABC", 4)
    check("linux-release23", 52842931817, "RJT", 6)
    check("linux-tier23", 52846272446, "RJDS", 8)
    check("linux-cold23", 52847937717, "RJLH", 8)
    check("windows-tier23", 52859928071, "RABC", 4)
