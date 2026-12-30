"""Check the two six-order Linux comparisons independently of the timing jobs."""
import csv
import itertools
import math
from pathlib import Path
import statistics


def sessions(path, middle, expected_run, hashes):
    from collections import defaultdict
    keys = "P" + middle + "J"
    scores = defaultdict(list)
    with path.open(encoding="utf8", newline="") as data:
        rows = list(csv.DictReader(data))
    if len(rows) != 18:
        raise ValueError("Expected 18 sessions in six rounds")
    orders = []
    for index in range(6):
        group = rows[index * 3:index * 3 + 3]
        orders.append(tuple(row["key"] for row in group))
        for j, row in enumerate(group, 1):
            if (int(row["run"]), int(row["round"]), int(row["position"])) != (expected_run, index + 1, j):
                raise ValueError("Unexpected VM or session order")
            if tuple(int(row[k]) for k in ("width", "height", "scale")) != (1280, 900, 1):
                raise ValueError("Unexpected display")
            key = row["key"]
            digest = bytes.fromhex(row["sha256"])
            if len(digest) != 32 or hashes.setdefault(key, digest) != digest:
                raise ValueError("Unexpected change in executable")
            times = [float(row[f"iteration_{n}"]) for n in range(1, 11)]
            score = statistics.mean(times)
            if not all(math.isfinite(x) and x > 0 for x in times) or not math.isclose(
                score, float(row["score"]), rel_tol=1e-12
            ):
                raise ValueError("Score mismatch")
            scores[key].append(score)
    if set(orders) != set(itertools.permutations(keys)) or len(set(hashes.values())) != len(hashes):
        raise ValueError("Wrong comparison schedule or duplicate executable")
    return scores


def report(name, scores, pairs):
    print(f"\n## {name}\n")
    print("| Linux build | Reference | Paired change | Wins |")
    print("| --- | --- | ---: | ---: |")
    for a, b in pairs:
        ratios = [x / y for x, y in zip(scores[a], scores[b], strict=True)]
        gain = statistics.geometric_mean(ratios) - 1
        print(f"| {a} | {b} | {gain:+.2%} | {sum(q > 1 for q in ratios)}/6 |")


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[1] / "docs"
    hashes = {}
    stock = sessions(root/"speedometer-23-linux.csv", "R", 52825187429, hashes)
    trial = sessions(root/"speedometer-23-linux-tags.csv", "T", 52833795142, hashes)
    report("Published packages", stock, ("RP", "JP", "JR"))
    report("Six-bit property tags", trial, ("TP", "JP", "TJ"))
