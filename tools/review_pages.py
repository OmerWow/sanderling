"""Recompute application timings from the paired Preview 23 navigation records."""

import csv
import math
from pathlib import Path
import statistics

# Each group ran in a randomized order and then in reverse.
JOBS = {
    "main": (20, 12, "inline22 stock23 inline23"),
    "packed": (20, 12, "inline23 nibble23 byte23"),
    "rotate": (40, 24, "inline23 nibble23 byte23"),
    "direct": (60, 36, "inline22 inline23 byte23"),
    "linux": (60, 36, "P J T"),
}
TASKS = {
    "pricing": ("load_ms", "calls", "repeated"),
    "reports": ("load_ms", "metrics"),
}


def read_times(source):
    runs = {}
    with source.open(encoding="utf8", newline="") as data:
        for row in csv.DictReader(data):
            key = (row["vm"], row["page"], int(row["round"]))
            group = runs.setdefault(key, {})
            name = row["build"]
            if name in group:
                raise ValueError(f"Duplicate {name} in {key}")
            values = {k: float(row[k]) for k in TASKS[row["page"]]}
            if not all(math.isfinite(v) and v > 0 for v in values.values()):
                raise ValueError(f"Bad timing for {name} in {key}")
            group[name] = values

    expected = set()
    for vm, (pricing, reports, names) in JOBS.items():
        builds = set(names.split())
        if vm != "linux":
            builds.update(("preview11", "preview14", "checkpoint"))
        for page, count in (("pricing", pricing), ("reports", reports)):
            for i in range(count):
                key = (vm, page, i)
                expected.add(key)
                if runs[key].keys() != builds:
                    raise ValueError(f"Missing or unexpected executable in {key}")
                if i % 2 and list(runs[key]) != list(reversed(runs[vm, page, i - 1])):
                    raise ValueError(f"Missing reverse order in {key}")
    if runs.keys() != expected:
        raise ValueError("Unexpected rounds")
    return runs


def report(runs, test, ref, vms):
    print(f"\n### {test} vs {ref} on {', '.join(vms)}\n")
    print("| Workload | Time change | Approx. 95% interval | Faster |")
    print("| --- | ---: | ---: | ---: |")
    for j, (page, tasks) in enumerate(TASKS.items()):
        groups = [runs[vm, page, i] for vm in vms for i in range(JOBS[vm][j])]
        for task in tasks:
            changes = [math.log(g[test][task] / g[ref][task]) for g in groups]
            blocks = [(x + y) / 2 for x, y in zip(changes[::2], changes[1::2], strict=True)]
            n = len(blocks)
            # Two-sided Student critical values for n - 1 degrees of freedom.
            t = {18: 2.109816, 30: 2.045230, 36: 2.030108, 60: 2.000995}[n]
            center = statistics.mean(blocks)
            radius = t * statistics.stdev(blocks) / math.sqrt(n)
            low, high = math.expm1(center - radius), math.expm1(center + radius)
            wins = sum(x < 0 for x in changes)
            print(f"| {page} {task} | {math.expm1(center):+.2%} | {low:+.2%} to {high:+.2%} | {wins}/{len(changes)} |")


if __name__ == "__main__":
    data = read_times(Path(__file__).resolve().parents[1] / "docs" / "speedometer-23-pages.csv")
    for ref in ("preview11", "preview14", "checkpoint", "inline23"):
        report(data, "byte23", ref, ["packed", "rotate", "direct"])
    report(data, "byte23", "inline22", ["direct"])
    report(data, "T", "P", ["linux"])
    report(data, "T", "J", ["linux"])
