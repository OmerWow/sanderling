"""Run three Linux executables in all six orders on a single VM."""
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


def compare(tags=False):
    names = dict(NAMES)
    orders = ORDERS
    if tags:
        names = {"P": "Preview 14", "T": "Six-bit tags", "J": "PR on Preview 23"}
        orders = tuple(s.replace("R", "T") for s in ORDERS)
    require(os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
            and sys.platform == "linux" and platform.machine() == "x86_64", "Expected hosted Linux")
    signal.signal(signal.SIGALRM, timeout)
    out = Path("results")
    cpus = subprocess.check_output(["lscpu"], text=True)
    host = dict(cpu=cpus, processes=os.cpu_count(), image=os.environ.get("ImageVersion"),
                arch=platform.machine(), system=sys.platform)
    (out / "host.json").write_text(json.dumps(host, indent=2))
    executables = {k: Path("engines") / k / "sanderling" for k in names}
    hashes = {k: hashlib.sha256(p.read_bytes()).hexdigest() for k,p in executables.items()}
    require(len(set(hashes.values())) == len(names), "Duplicate executable")
    require(hashes["J"] == (out/"builds.sha256").read_text().split()[0], "Wrong PR executable")
    if tags:
        require(hashes["T"] == (out/"tags.sha256").read_text().split()[0], "Wrong tag build")
    scores = {k: [] for k in names}
    lines = ["## Speedometer 3.1 on Linux x64", "",
             "| Round | Order | " + " | ".join(names.values()) + " |",
             "| ---: | --- | ---: | ---: | ---: |"]
    for i, order in enumerate(orders, 1):
        for k in order:
            folder = out/f"round-{i}-{k}"
            print(folder, names[k], flush=True)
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
        lines.append(f"| {i} | {order} | " + " | ".join(f"{scores[k][-1]:.5f}" for k in names) + " |")
    lines += ["", "| Comparison | Paired change | Wins |", "| --- | ---: | ---: |"]
    pairs = ("TP", "JP", "TJ") if tags else ("RP", "JP", "JR")
    for a,b in pairs:
        ratios = [x/y for x,y in zip(scores[a], scores[b], strict=True)]
        change = statistics.geometric_mean(ratios) - 1
        lines.append(f"| {a} vs {b} | {change:+.2%} | {sum(x>1 for x in ratios)}/6 |")
    text = "\n".join(lines) + "\n"
    print(text)
    (out/"summary.md").write_text(text)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as file:
        file.write(text)


if __name__ == "__main__":
    compare(tags=sys.argv[1:] == ["--tags"])
