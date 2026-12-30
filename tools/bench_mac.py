"""Compare two isolated changes with the PR and Preview 14 on one Mac."""
import hashlib
import json
import os
from pathlib import Path
import signal
import statistics
import sys
import time
import traceback

from bench_images import compare
from bench_speedometer import REVISION, require, run


OUT = Path("results")
REFS = {
    "pr22": "c02edba219d48136d91387bfb888dd715abd31e7",
    "wake22": "01cd835dffe4da8c233a8035375c402548518a31",
    "svg22": "4856cf9d1e89891b9d4175a86fc9e56ed06f9cf3",
}
ORDER = ("preview14", "pr22", "svg22", "wake22")


def binaries():
    inputs = (OUT / "builds.txt").read_text().splitlines()
    require(len(inputs) == len(REFS), "The build job must produce exactly three apps")
    digests = {"preview14": "3f8b37dd13a5e5fca7912b5a3ffb3aa83746b53783bf8f87232637fe26a0ce71"}
    for row in inputs:
        name, source, digest = row.split()
        require(name in REFS and source == REFS[name], f"Unexpected build {name}")
        digests[name] = digest
    require(len(set(digests.values())) == len(ORDER), "Duplicate or missing apps")
    apps = {name: Path(name)/"Sanderling.app/Contents/MacOS/sanderling" for name in ORDER}
    for label, app in apps.items():
        require(hashlib.sha256(app.read_bytes()).hexdigest() == digests[label], "Browser changed")
    return apps, digests


def timeout(*_):
    raise TimeoutError("The browser did not finish the session in 20 minutes")


def score(apps, digests):
    viewport = None
    values = {k: [] for k in apps}
    records = []
    signal.signal(signal.SIGALRM, timeout)
    for i, order in enumerate((ORDER, ORDER[::-1]), 1):
        for position, label in enumerate(order, 1):
            folder = OUT / f"round-{i}-{label}"
            print(folder, flush=True)
            record = {"round": i, "position": position, "label": label, "start": time.time()}
            try:
                signal.alarm(1200)
                run(apps[label], Path("benchmark"), folder)
                info = json.loads((folder/"score.json").read_bytes())
                require(info["revision"] == REVISION and info["sha256"] == digests[label],
                        "Unexpected source or executable")
                viewport = viewport or info["viewport"]
                require(viewport == info["viewport"], "Viewport changed across sessions")
                record["score"] = info["score"]
                record["viewport"] = viewport
                values[label].append(info["score"])
            except Exception as exc:
                traceback.print_exc()
                record["failure"] = str(exc)[:240]
            finally:
                signal.alarm(0)
                record["finish"] = time.time()
                records.append(record)
                (OUT/"sessions.json").write_text(json.dumps(records, indent=2))
    require(all(len(x)==2 for x in values.values()), "Incomplete trial. No combined gain reported.")
    lines = ["## Speedometer 3.1 on macOS", "", f"Viewport {viewport} in every session. Opposite orders.",
             "", "| App | First round | Second round | vs Preview 14 | vs PR 9 |", "| --- | ---: | ---: | ---: | ---: |"]
    for k, v in values.items():
        vs = [statistics.geometric_mean(a/b for a,b in zip(v,values[ref]))-1 for ref in ("preview14","pr22")]
        lines.append(f"| {k} | {v[0]:.5f} | {v[1]:.5f} | {vs[0]:+.2%} | {vs[1]:+.2%} |")
    text = "\n".join(lines) + "\n"
    print(text)
    (OUT/"summary.md").write_text(text)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        summary.write(text)


if __name__ == "__main__":
    require(sys.platform == "darwin" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted",
            "Use a GitHub macOS runner")
    apps, digests = binaries()
    if sys.argv[1] == "check":
        compare({k: apps[k] for k in REFS})
    elif sys.argv[1] == "score":
        score(apps, digests)
    else:
        sys.exit("Expected check or score")
