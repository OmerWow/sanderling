"""Recalculate the paired Speedometer results for each Windows report."""

import csv
import math
from pathlib import Path
import statistics


# Each entry gives the three source builds in slot order A, B, C.
SCHEDULES = {
    22: {
        "main": ("inline21", "stock22", "inline22"),
        "switch": ("inline21", "stock22", "inline22"),
        "native": ("inline22", "saved22", "direct22"),
        "pgo": ("inline22", "sparse22", "complete22"),
        "clip": ("inline22", "ordered22", "grouped22"),
        "transition": ("inline22", "single22", "tiny22"),
        "launch": ("inline22", "prepared22", "transfer22"),
        "images": ("inline22", "shared22", "ahead22"),
    },
    23: {
        "main": ("inline22", "stock23", "inline23"),
        "packed": ("inline23", "nibble23", "byte23"),
        "rotate": ("inline23", "nibble23", "byte23"),
        "direct": ("inline22", "inline23", "byte23"),
    },
}


def validate(source, schedule, binaries):
    trials, runs = {}, {}
    orders = ("PACB", "ABPC", "BCAP", "CPBA")
    with source.open(encoding="utf8", newline="") as data:
        for row in csv.DictReader(data):
            label = row["binary"]
            digest = row["sha256"]
            if len(bytes.fromhex(digest)) != 32 or binaries.setdefault(label, digest) != digest:
                raise ValueError(f"Binary changed for {label}")
            values = [float(row[f"iteration_{i}"]) for i in range(1, 11)]
            score = statistics.mean(values)
            if not all(math.isfinite(v) and v > 0 for v in values) or not math.isclose(
                score, float(row["score"]), rel_tol=1e-12
            ):
                raise ValueError(f"Invalid score for {label}")
            name = row["trial"]
            if runs.setdefault(name, int(row["run"])) != int(row["run"]):
                raise ValueError(f"Multiple jobs recorded for {name}")
            trial = trials.setdefault(name, {})
            group = trial.setdefault(label, {})
            round_id = int(row["round"])
            position = int(row["position"])
            if round_id not in range(1, 5) or position not in range(1, 5):
                raise ValueError("Round and position must be between 1 and 4")
            order = ("PABC", "ACPB", "CBAP", "BPCA") if name == "switch" else orders
            if name == "rotate":
                order = ("PCBA", "CAPB", "ABCP", "BPAC")
            slot = row["slot"]
            if name not in schedule or slot != order[round_id - 1][position - 1]:
                raise ValueError(f"Unexpected rotation for {label} in {name}")
            if label != ("preview14", *schedule[name])["PABC".index(slot)]:
                raise ValueError(f"Unexpected rotation for {label} in {name}")
            if round_id in group:
                raise ValueError(f"Repeated round for {label}")
            group[round_id] = (score, position)
    if trials.keys() != schedule.keys():
        raise ValueError("Missing or unexpected run")
    if len(set(runs.values())) != len(trials) or len(set(binaries.values())) != len(binaries):
        raise ValueError("Wrong number of comparisons or duplicate executables")
    expected = {1, 2, 3, 4}
    for name, groups in trials.items():
        if set(groups) != {"preview14", *schedule[name]}:
            raise ValueError(f"Missing baseline in {name}")
        for rounds in groups.values():
            if rounds.keys() != expected or {v[1] for v in rounds.values()} != expected:
                raise ValueError(f"Incomplete rotation in {name}")
        for i in expected:
            if {g[i][1] for g in groups.values()} != expected:
                raise ValueError(f"Repeated position in {name} round {i}")
    return trials


def report(version, trials):
    def compare(name, test, base, groups):
        ratios = [trial[test][i][0] / trial[base][i][0] for trial in groups for i in range(1, 5)]
        wins = sum(value > 1 for value in ratios)
        delta = statistics.geometric_mean(ratios) - 1
        print(f"| {name} | {test} | {base} | {delta:+.2%} | {wins}/{len(ratios)} |")

    candidate = f"inline{version}"
    stock = f"stock{version}"
    print(f"\n## Preview {version} on Windows\n")
    print("| Run | Build | Reference | Score change | Wins |")
    print("| --- | --- | --- | ---: | ---: |")
    compare("Pooled", candidate, "preview14", trials.values())
    compare("Stock controls", candidate, stock, [trial for trial in trials.values() if stock in trial])
    if version == 23:
        for tag in ("nibble23", "byte23"):
            tagged = [v for v in trials.values() if tag in v]
            compare("All tag trials", tag, candidate, tagged)
            compare("All tag trials", tag, "preview14", tagged)
        compare("PR control", "byte23", "inline22", [trials["direct"]])
    for name, trial in trials.items():
        compare(name, candidate, "preview14", [trial])
        for label in trial:
            if label not in {"preview14", candidate}:
                compare(name, label, candidate, [trial])
                if version >= 23:
                    compare(name, label, "preview14", [trial])


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[1] / "docs"
    digests = {}
    for version, schedule in SCHEDULES.items():
        report(version, validate(root / f"speedometer-{version}.csv", schedule, digests))
