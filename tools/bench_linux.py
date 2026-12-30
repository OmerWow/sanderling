"""Compare a local Preview 23 build with the two published Linux executables."""
import hashlib
import json
import os
from pathlib import Path
import platform
import signal
import statistics
import subprocess
import sys

from bench_speedometer import REVISION, require, run


ORDERS = ("PRJ", "JRP", "RJP", "PJR", "JPR", "RPJ")
NAMES = {"P": "Preview 14", "R": "Preview 23", "J": "PR on Preview 23"}


def timeout(*_):
    raise TimeoutError("Single session exceeded 20 minutes")


def compare():
    require(os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
            and sys.platform == "linux" and platform.machine() == "x86_64", "Expected hosted Linux")
    signal.signal(signal.SIGALRM, timeout)
    out = Path("results")
    cpus = subprocess.check_output(["lscpu"], text=True)
    host = dict(cpu=cpus, processes=os.cpu_count(), image=os.environ.get("ImageVersion"),
                arch=platform.machine(), system=sys.platform)
    (out / "host.json").write_text(json.dumps(host, indent=2))
    executables = {k: Path("engines") / k / "sanderling" for k in NAMES}
    hashes = {k: hashlib.sha256(p.read_bytes()).hexdigest() for k,p in executables.items()}
    require(len(set(hashes.values())) == len(NAMES), "Duplicate executable")
    require(hashes["J"] == (out/"builds.sha256").read_text().split()[0], "Wrong PR executable")
    scores = {k: [] for k in NAMES}
    lines = ["## Speedometer 3.1 on Linux x64", "",
             "| Round | Order | Preview 14 | Preview 23 | PR on Preview 23 |",
             "| ---: | --- | ---: | ---: | ---: |"]
    for i, order in enumerate(ORDERS, 1):
        for k in order:
            folder = out/f"round-{i}-{k}"
            print(folder, NAMES[k], flush=True)
            try:
                signal.alarm(1200)
                run(executables[k], Path("benchmark"), folder)
            except Exception:
                if (folder/"browser.log").exists():
                    print((folder/"browser.log").read_text(errors="replace")[-700:])
                raise
            finally:
                signal.alarm(0)
            info = json.loads((folder/"score.json").read_bytes())
            require(info["viewport"] == [1280, 900, 1], "Unexpected window")
            require(info["sha256"] == hashes[k] and info["revision"] == REVISION, "Inputs changed")
            scores[k].append(info["score"])
        lines.append(f"| {i} | {order} | " + " | ".join(f"{scores[k][-1]:.5f}" for k in NAMES) + " |")
    lines += ["", "| Comparison | Paired change | Wins |", "| --- | ---: | ---: |"]
    for a,b in ("RP", "JP", "JR"):
        ratios = [x/y for x,y in zip(scores[a], scores[b], strict=True)]
        change = statistics.geometric_mean(ratios) - 1
        lines.append(f"| {a} vs {b} | {change:+.2%} | {sum(x>1 for x in ratios)}/6 |")
    text = "\n".join(lines) + "\n"
    print(text)
    (out/"summary.md").write_text(text)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as file:
        file.write(text)


if __name__ == "__main__":
    compare()
