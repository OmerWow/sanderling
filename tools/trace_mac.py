"""Unscored desktop diagnostic. Run only on a disposable GitHub macOS VM."""
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time

from bench_speedometer import Browser, Page, Server, REVISION, export, require, verify


ROOT = Path("results")
WATCH = ("perf.webkit.org/public/v3/", "newssite/news-next/dist/index.html",
         "charts/dist/chartjs.html")
MAX_SAMPLES = 12


def command(*args):
    return subprocess.check_output(args, text=True, timeout=10)


def processes(browser):
    entries = {}
    lines = command("ps", "-ax", "-o", "pid=,ppid=,rss=,time=,comm=")
    for line in lines.splitlines():
        fields = line.split(None, 4)
        if len(fields) != 5 or "sanderling" not in fields[-1].lower():
            continue
        pid, parent, rss, cpu, _ = fields
        seconds = 0
        for part in cpu.split(":"):
            seconds = seconds * 60 + float(part)
        entries[int(pid)] = [int(parent), int(rss), round(seconds, 3)]
    own = {browser}
    while True:
        more = {pid for pid, data in entries.items() if data[0] in own} - own
        if not more:
            return {pid: entries[pid] for pid in own if pid in entries}
        own.update(more)


def inspect_at(browser, index):
    if browser.poll() is not None:
        return
    folder = ROOT / "samples"
    pending = []
    for pid in processes(browser.pid):
        if browser.poll() is not None:
            break
        # Use the ordinary macOS sampling tool on this browser and its own subprocesses.
        path = folder / f"{index}-{pid}"
        start = time.time()
        with path.with_suffix(".threads").open("wb") as details:
            subprocess.run(["ps", "-M", "-p", str(pid)], stdout=details, stderr=details)
        with path.with_suffix(".log").open("wb") as log:
            proc = subprocess.Popen(["sample", str(pid), "2", "10", "-file", str(path.with_suffix(".txt"))],
                                    stdout=log, stderr=log)
        pending.append((path, proc, start))
    for path, proc, start in pending:
        try:
            proc.wait(timeout=16)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        path.with_suffix(".json").write_text(json.dumps([start, time.time(), proc.returncode]))
    return any(p.returncode == 0 and path.with_suffix(".txt").is_file() for path, p, _ in pending)


def watch(browser, stop):
    with (ROOT / "resources.jsonl").open("w") as log:
        i = 0
        last = None
        previous = started = time.time()
        index = 0
        can_sample = True
        busy = 0
        while not stop.is_set() and browser.poll() is None:
            start = time.time()
            data = {"t": start, "ps": processes(browser.pid)}
            if i % 6 == 0:
                data["memory"] = command("vm_stat")
            data["end"] = time.time()
            print(json.dumps(data), file=log, flush=True)
            # Later iterations can serve all their pages from the normal HTTP cache.
            # Check what the browser is doing while the content process stops using CPU.
            # Reserve most samples for periods in which both processes are idle.
            current = data["ps"]
            if (last and len(current) >= 2 and last["ps"].keys() == current.keys() and
                    start - started >= 10 and start - previous >= 7 and index < MAX_SAMPLES):
                used = sum(values[2] - last["ps"][pid][2] for pid, values in current.items())
                content = sum(v[2] - last["ps"][p][2] for p, v in current.items() if p != browser.pid)
                idle = used < .12 * (start - last["t"])
                if idle or (content < .08 * (start - last["t"]) and busy < 4):
                    if not idle:
                        busy += 1
                    previous = start
                    index += 1
                    if can_sample:
                        can_sample = inspect_at(browser, index)
                        print("Observed", index, "idle" if idle else "busy", round(used, 3), can_sample, flush=True)
                    else:
                        # The signed app may decline profiling. Keep only public CPU statistics.
                        for pid in current:
                            file = ROOT / "samples" / f"{index}-{pid}.threads"
                            with file.open("wb") as out:
                                subprocess.run(["ps", "-M", "-p", str(pid)], stdout=out, stderr=out)
            last = data
            i += 1
            stop.wait(.35)


class Observer(Page):
    def do_GET(self):
        path = self.path.partition("?")[0]
        for suite, match in enumerate(WATCH):
            if path.endswith("/" + match):
                self.server.visits[suite] += 1
                index = self.server.visits[suite]
                with (ROOT / "requests.jsonl").open("a") as log:
                    print(json.dumps([time.time(), suite, index, match]), file=log)
                break
        super().do_GET()


def timeline(browser):
    # Read the benchmark's existing user timing entries only after the session has finished.
    prefix = 'performance.getEntriesByType("measure")'
    n = browser.evaluate(prefix + ".length")
    entries = []
    for start in range(0, n, 60):
        expr = prefix + f".slice({start},{start + 60}).map(x=>[x.name,x.startTime,x.duration])"
        entries.extend(json.loads(browser.evaluate("JSON.stringify(" + expr + ")")))
    now = time.time() * 1000
    clock = browser.evaluate("[performance.timeOrigin,performance.now(),Date.now()]")
    (ROOT / "timing.json").write_text(json.dumps(dict(entries=entries, clock=clock,
                                                      before=now, after=time.time()*1000)))
    print(len(entries), "timing entries", clock, flush=True)


def main():
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "darwin":
        raise RuntimeError("Requires a GitHub macOS VM")
    exe = Path(os.environ["APP22"]).resolve()
    digest = hashlib.sha256(exe.read_bytes()).hexdigest()
    require(digest == "7e594d88c5539dc910f7c45391fbbcae61c5549592895ef565dc4870b507d517",
            "Executable does not match the measured Preview 22")
    (ROOT / "samples").mkdir()
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        expected = export(Path("benchmark"), folder)
        with Server(("127.0.0.1", 0), lambda *a: Observer(*a, directory=folder)) as server:
            server.visits = Counter()
            threading.Thread(target=server.serve_forever, daemon=True).start()
            with (ROOT / "browser.log").open("wb") as err, subprocess.Popen(
                [str(exe), "--mcp", "--show"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=err, text=True, encoding="utf8",
            ) as p:
                stop = threading.Event()
                observer = threading.Thread(target=watch, args=(p, stop), daemon=True)
                observer.start()
                try:
                    browser = Browser(p)
                    data, info = browser.measure(f"http://127.0.0.1:{server.server_port}/", ROOT)
                    verify(data, expected)
                    print("All 580 actions present. Exclude this diagnostic from scores.", server.visits)
                    meta = dict(browser=p.pid, revision=REVISION, viewport=info["viewport"],
                                sha256=digest, visits=server.visits, diagnostic=True)
                    (ROOT / "trace.json").write_text(json.dumps(meta, indent=2))
                    timeline(browser)
                finally:
                    stop.set()
                    observer.join(timeout=12)
                    p.stdin.close()
                    try:
                        p.wait(timeout=30)
                    except subprocess.TimeoutExpired:
                        p.kill()
                        raise
                    server.shutdown()
            require(p.returncode == 0, "Unexpected browser termination")
            for file in ("browser.log", "resources.jsonl", "requests.jsonl"):
                path = ROOT / file
                print(file, path.stat().st_size if path.exists() else "absent")


if __name__ == "__main__":
    main()
