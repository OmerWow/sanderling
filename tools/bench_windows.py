"""Compare the engine builds and Preview 24 on a single GitHub-hosted VM."""

import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys

from bench_speedometer import REVISION


# Each block of four balances positions and ordered neighbors.
ORDERS = ("RACB", "ABRC", "BCAR", "CRBA", "RCAB", "CBRA", "BACR", "ARBC")
LABELS = {"R": "Preview 24", "A": "inline24", "B": "depth24", "C": "size24"}


def applications():
    builds = {"preview24": Path(os.environ["PREVIEW24"])}
    for k in "ABC":
        builds[LABELS[k]] = Path("engines") / ("engine-" + LABELS[k]) / "sanderling.exe"
    return builds


def compare():
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
        sys.exit("Use the GitHub-hosted Windows workflow.")
    out = Path("results")
    harness = Path(__file__).with_name("bench_speedometer.py")
    builds = dict(zip("RABC", applications().values(), strict=True))
    for group in (ORDERS[:4], ORDERS[4:]):
        if any(set(position) != set(builds) for position in zip(*group, strict=True)):
            raise ValueError("Unequal position counts")
        if len({order[i:i+2] for order in group for i in range(3)}) != 12:
            raise ValueError("Unequal neighbor counts")
    scores = {key: [] for key in builds}
    digests = {}
    for key, path in builds.items():
        with path.open("rb") as stream:
            digests[key] = hashlib.file_digest(stream, "sha256").hexdigest()
    lines = ["## Speedometer 3.1 on one Windows VM", "",
             "Software graphics, fresh profiles, 850 × 650 CSS pixels. Higher scores are faster.",
             "", "| Round | Build | Score |", "|---|---|---:|"]
    for i, order in enumerate(ORDERS, 1):
        for key in order:
            folder = out / f"round-{i}-{key}"
            print(f"Round {i} / {key} / {LABELS[key]}", flush=True)
            subprocess.run([sys.executable, "-u", harness, "--compact", builds[key],
                            "benchmark", folder], check=True)
            info = json.loads((folder / "score.json").read_bytes())
            if info["viewport"] != [850, 650, 1] or info["revision"] != REVISION:
                raise ValueError("Unexpected viewport or benchmark version")
            if digests[key] != info["sha256"]:
                raise ValueError("Executable changed during the run")
            score = info["score"]
            scores[key].append(score)
            lines.append(f"| {i} | {key} · {LABELS[key]} | {score:.3f} |")
    if len(set(digests.values())) != len(builds):
        raise ValueError("Expected four distinct binaries")
    lines.extend(["", "| Build | Median |", "|---|---:|"])
    for key, group in scores.items():
        lines.append(f"| {key} · {LABELS[key]} | {statistics.median(group):.3f} |")
    lines.extend(["", "Changes use the geometric mean of within-round score ratios.",
                  "", "| Comparison | Change | Wins |", "|---|---:|---:|"])
    for trial, base in ("AR", "BR", "CR", "BA", "CB", "CA"):
        ratios = [t / b for t, b in zip(scores[trial], scores[base], strict=True)]
        change = statistics.geometric_mean(ratios) - 1
        wins = sum(r > 1 for r in ratios)
        lines.append(f"| {trial} vs {base} | {change:+.2%} | {wins}/{len(ratios)} |")
    text = "\n".join(lines) + "\n"
    print(text, flush=True)
    (out / "summary.md").write_text(text, encoding="utf8")
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf8") as summary:
        summary.write(text)


if __name__ == "__main__":
    compare()
