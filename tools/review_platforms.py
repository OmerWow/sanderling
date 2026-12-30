"""Verify the two pairs for each packaged platform and keep them separate."""
import csv
import math
from pathlib import Path
import statistics


def pairs(source):
    sessions, hashes, displays = {}, {}, {}
    with source.open(encoding="utf8", newline="") as data:
        for row in csv.DictReader(data):
            name, release = row["platform"], int(row["release"])
            index, position = int(row["round"]), int(row["position"])
            if index not in (1, 2) or position not in (1, 2) or release != (14 if position == index else 22):
                raise ValueError("Unexpected session order")
            display = tuple(int(row[k]) for k in ("run", "width", "height", "scale"))
            if display != displays.setdefault(name, display):
                raise ValueError(f"VM or display changed during the {name} comparison")
            digest = bytes.fromhex(row["sha256"])
            if len(digest) != 32 or digest != hashes.setdefault((name, release), digest):
                raise ValueError(f"Executable changed for {name} Preview {release}")
            it = [float(row[f"iteration_{i}"]) for i in range(1, 11)]
            score = statistics.mean(it)
            if not all(math.isfinite(x) and x > 0 for x in it) or not math.isclose(
                score, float(row["score"]), rel_tol=1e-12
            ):
                raise ValueError("Session score does not match the ten iterations")
            group = sessions.setdefault(name, {})
            if (index, release) in group:
                raise ValueError("Duplicate session")
            group[index, release] = score
    if set(sessions) != {"linux", "mac"} or len(set(hashes.values())) != 4:
        raise ValueError("Expected two distinct releases on each platform")
    if any(len(g) != 4 for g in sessions.values()):
        raise ValueError("Incomplete comparison")
    return sessions


if __name__ == "__main__":
    source = Path(__file__).resolve().parents[1] / "docs" / "platforms-22.csv"
    print("| Platform | Preview 14 | Preview 22 | Paired gain |")
    print("| --- | ---: | ---: | ---: |")
    for name, rows in pairs(source).items():
        a, b = ([rows[i, v] for i in (1, 2)] for v in (14, 22))
        gain = statistics.geometric_mean(y / x for x, y in zip(a, b)) - 1
        print(f"| {name} | {statistics.median(a):.4f} | {statistics.median(b):.4f} | {gain:+.2%} |")
