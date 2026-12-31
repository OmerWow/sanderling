"""Replicate pricing and reports with every order and its reverse on a new VM."""
import itertools
import json
import os
from pathlib import Path
import random
import statistics
import sys
import threading
from http.server import HTTPServer

from bench_engine import Page, run, workload


def rotations(keys, cycles):
    rng = random.Random(24)
    pairs = [p for p in itertools.permutations(keys) if p < p[::-1]]
    for _ in range(cycles):
        rng.shuffle(pairs)
        for order in pairs:
            if rng.randrange(2):
                order = order[::-1]
            yield order
            yield order[::-1]


def measure(apps, name, cycles):
    body, fields, expected = workload(name)
    path = Path("results")/(name + ".jsonl")
    orders = list(rotations(tuple(apps), cycles))
    for start in range(0, len(orders), 24):
        assert set(orders[start:start+24]) == set(itertools.permutations(apps))
    times = {key: [] for key in apps}
    with HTTPServer(("127.0.0.1", 0), Page) as server, path.open("x") as out:
        server.pages = {"/suite": body}
        url = f"http://127.0.0.1:{server.server_port}/suite"
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            for i, order in enumerate(orders):
                for k in order:
                    row = run(apps[k], url, {}, False, fields)
                    if row["results"] != expected:
                        raise ValueError(f"Wrong result in {name} round {i} from {k}")
                    times[k].append([row["load_ms"], *[row["ms"][f] for f in fields]])
                    print(json.dumps(dict(round=i, build=k, **row)), file=out, flush=True)
                if (i + 1) % 24 == 0:
                    print(name, i + 1, "rounds complete")
        finally:
            server.shutdown()
    print(name, "median milliseconds for load and", *fields)
    for k, rows in times.items():
        print(k, *[round(statistics.median(c), 3) for c in zip(*rows, strict=True)])


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or len(sys.argv) != 5:
        sys.exit("Run the four-build comparison on GitHub.")
    apps = dict(zip("RJDS", map(Path, sys.argv[1:]), strict=True))
    assert len(set(apps.values())) == 4
    measure(apps, "pricing", 5)
    measure(apps, "reports", 3)
