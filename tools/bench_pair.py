"""Run two balanced pairs of unmodified browser builds on one GitHub-hosted VM."""
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import sys

from bench_speedometer import REVISION, run


def measure(executables):
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise RuntimeError("This benchmark requires a hosted runner")
    out = Path("results")
    host = {"system": sys.platform, "machine": platform.machine(), "image": os.environ.get("ImageVersion"),
            "processors": os.cpu_count(), "python": sys.version}
    host["cpu"] = subprocess.check_output(
        ["sysctl", "-n", "machdep.cpu.brand_string"] if sys.platform == "darwin" else ["lscpu"],
        text=True).strip()
    print(json.dumps(host, indent=2))
    (out / "host.json").write_text(json.dumps(host, indent=2), encoding="utf8")
    digests = [hashlib.sha256(path.read_bytes()).hexdigest() for path in executables]
    if len(set(digests)) != 2:
        raise RuntimeError("Two different executables are required")
    viewport = None
    runs = [[], []]
    lines = ["## Speedometer 3.1 on " + sys.platform + " " + host["machine"], "",
             "| Round | First | Second | Change |", "|---|---:|---:|---:|"]
    for i, pair in enumerate(((0, 1), (1, 0)), 1):
        for k in pair:
            folder = out / f"round-{i}-{k}"
            print(folder, executables[k], flush=True)
            try:
                run(executables[k], Path("benchmark"), folder)
            except Exception:
                if (folder / "browser.log").is_file():
                    print((folder / "browser.log").read_text(encoding="utf8", errors="replace")[-1800:])
                raise
            info = json.loads((folder / "score.json").read_bytes())
            viewport = viewport or info["viewport"]
            if (info["viewport"] != viewport or info["revision"] != REVISION or
                    info["sha256"] != digests[k]):
                raise RuntimeError("The display, benchmark source or executable changed")
            runs[k].append(info["score"])
        lines.append(f"| {i} | {runs[0][-1]:.4f} | {runs[1][-1]:.4f} | {runs[1][-1]/runs[0][-1]-1:+.2%} |")
    change = statistics.geometric_mean(b/a for a, b in zip(*runs)) - 1
    lines.extend(["", f"Viewport {viewport}. Two pairs in opposite orders. Paired change {change:+.2%}.",
                  "", "The columns use input order. Higher is faster. A single VM gives limited precision."])
    report = "\n".join(lines) + "\n"
    print(report)
    (out / "summary.md").write_text(report, encoding="utf8")
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf8") as f:
        f.write(report)


if __name__ == "__main__":
    measure([Path(sys.argv[1]), Path(sys.argv[2])])
