"""Recalculate the paired Speedometer results in the Preview 22 benchmark report."""

import csv
import math
from pathlib import Path
import statistics


def validate(source):
    trials, binaries, runs, slots = {}, {}, {}, {}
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
            slot = row["slot"]
            if slot != order[round_id - 1][position - 1] or slots.setdefault((name, slot), label) != label:
                raise ValueError(f"Unexpected rotation for {label} in {name}")
            if round_id in group:
                raise ValueError(f"Repeated round for {label}")
            group[round_id] = (score, position)
    if set(trials) != {"main", "switch", "native", "pgo", "clip", "transition", "launch", "images"}:
        raise ValueError("Missing or unexpected run")
    if len(set(runs.values())) != len(trials) or len(set(binaries.values())) != len(binaries):
        raise ValueError("Wrong number of comparisons or duplicate executables")
    expected = {1, 2, 3, 4}
    for name, groups in trials.items():
        if len(groups) != 4 or not {"preview14", "inline22"}.issubset(groups):
            raise ValueError(f"Missing baseline in {name}")
        for rounds in groups.values():
            if rounds.keys() != expected or {v[1] for v in rounds.values()} != expected:
                raise ValueError(f"Incomplete rotation in {name}")
        for i in expected:
            if {g[i][1] for g in groups.values()} != expected:
                raise ValueError(f"Repeated position in {name} round {i}")
    return trials


def report(trials):
    def compare(name, test, base, groups):
        ratios = [trial[test][i][0] / trial[base][i][0] for trial in groups for i in range(1, 5)]
        wins = sum(value > 1 for value in ratios)
        delta = statistics.geometric_mean(ratios) - 1
        print(f"| {name} | {test} | {base} | {delta:+.2%} | {wins}/{len(ratios)} |")

    print("| Run | Build | Reference | Score change | Wins |")
    print("| --- | --- | --- | ---: | ---: |")
    compare("Pooled", "inline22", "preview14", trials.values())
    compare("Pooled", "inline22", "stock22", [trials["main"], trials["switch"]])
    for name, trial in trials.items():
        compare(name, "inline22", "preview14", [trial])
        for label in trial:
            if label not in {"preview14", "inline22"}:
                compare(name, label, "inline22", [trial])


if __name__ == "__main__":
    report(validate(Path(__file__).resolve().parents[1] / "docs" / "speedometer-22.csv"))
