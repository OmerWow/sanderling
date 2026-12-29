"""Run all of Speedometer 3.1 in a fresh, visible Sanderling window.

Supply an executable and a Git checkout of WebKit/Speedometer containing
release/3.1. The server reads the pinned tree and ignores working tree edits.
The app runs its normal Start Test action. No code is inserted into workloads.
Use --left-monitor to open the window on the leftmost secondary display.
"""

import argparse
import base64
import hashlib
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import math
import os
from pathlib import Path
import re
import statistics
import subprocess
import tarfile
import tempfile
import threading
import time


REVISION = "1386415be8fef2f6b6bbdbe1828872471c5d802a"
ITERATIONS = 10


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def export(source, folder):
    git = ["git", "-C", str(source), "-c", "core.autocrlf=false"]
    cmd = [*git, "archive", "--format=tar", REVISION]
    with subprocess.Popen(cmd, stdout=subprocess.PIPE) as proc:
        with tarfile.open(fileobj=proc.stdout, mode="r|") as archive:
            archive.extractall(folder, filter="data")
        require(proc.wait() == 0, "Could not export Speedometer 3.1")
    files = subprocess.check_output([*git, "ls-tree", "-zr", REVISION])
    for item in files.rstrip(b"\0").split(b"\0"):
        meta, name = item.decode().split("\t", 1)
        data = (folder / name).read_bytes()
        blob = hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
        require(blob == meta.split()[-1], f"Unexpected upstream contents in {name}")

    # Check each action by name, including actions with a generated item count.
    text = (folder / "resources/tests.mjs").read_text(encoding="utf8")
    count = re.search(r"const numberOfItemsToAdd = (\d+);", text).group(1)
    expected = {}
    for name, body in re.findall(r'^    name: "([^"\n]+)",\n(.*?)(?=^\}\);)', text, re.S | re.M):
        if "disabled: true" not in body:
            steps = re.findall(r'new BenchmarkTestStep\(["\x60]([^"\x60]+)', body)
            expected[name] = [s.replace('${numberOfItemsToAdd}', count) for s in steps]
    require(len(expected) == 20 and sum(map(len, expected.values())) == 58, "Unexpected suite list")
    return expected


def verify(rows, expected):
    require(len(rows) == ITERATIONS, "Incomplete iteration count")
    for row in rows:
        require(list(row["tests"]) == list(expected), "Suite mismatch")
        totals = []
        for name, suite in row["tests"].items():
            require(list(suite["tests"]) == expected[name], f"Action mismatch in {name}")
            total = 0
            for action in suite["tests"].values():
                times = action["tests"]
                require(set(times) == {"Sync", "Async"}, "Missing duration")
                require(all(math.isfinite(t) and t >= 0 for t in times.values()), "Invalid time")
                elapsed = sum(times.values())
                require(elapsed > 0 and math.isclose(elapsed, action["total"]), "Invalid duration")
                total += elapsed
            require(math.isclose(total, suite["total"]), f"Invalid total in {name}")
            totals.append(total)
        geomean = statistics.geometric_mean(totals)
        require(math.isclose(sum(totals), row["total"]), "Invalid iteration total")
        require(math.isclose(geomean, row["geomean"]), "Invalid geometric mean")
        require(math.isclose(1000 / geomean, row["score"]), "Invalid iteration score")
    return statistics.mean(row["score"] for row in rows)


class Browser:
    def __init__(self, proc):
        self.proc = proc
        self.seq = 0
        self.request("initialize", {
            "protocolVersion": "2025-11-25",
            "clientInfo": {"name": "Sanderling benchmark", "version": "1"},
            "capabilities": {},
        })
        self.request("notifications/initialized", {})

    def request(self, method, params):
        self.seq += 1
        message = dict(jsonrpc="2.0", method=method, params=params)
        if not method.startswith("notifications/"):
            message["id"] = self.seq
        print(json.dumps(message), file=self.proc.stdin, flush=True)
        if "id" in message:
            reply = json.loads(self.proc.stdout.readline())
            require(reply.get("id") == self.seq and "result" in reply, str(reply)[:300])
            return reply["result"]

    def call(self, name, **args):
        result = self.request("tools/call", dict(name=name, arguments=args))
        require(not result.get("isError"), str(result)[:300])
        return result["content"][0]

    def evaluate(self, script):
        text = self.call("evaluate", script=script)["text"]
        return json.loads(text.splitlines()[1])

    def measure(self, url, out, *, compact=False):
        self.call("open", url=url)
        time.sleep(1)
        title, address, width, height, scale = self.evaluate(
            "[document.title, location.href, innerWidth, innerHeight, devicePixelRatio]"
        )
        require(title == "Speedometer 3.1" and address.split("#")[0] == url, "Wrong benchmark")
        require(width >= 850 and height >= 650, "Viewport too small")
        if compact:
            require((width, height) == (850, 650), "Compact viewport did not settle")
        self.viewport = [width, height, scale]
        self.check_focus()
        self.evaluate('document.querySelector(".start-tests-button").click(); true')
        start = time.monotonic()
        while time.monotonic() - start < 1200:
            time.sleep(12)
            self.check_focus()
            state, progress, score, delta = self.evaluate(
                '[location.hash, document.getElementById("info-progress").textContent,'
                'document.getElementById("result-number").textContent,'
                'document.getElementById("confidence-number").textContent]'
            )
            require(score != "Error", "Speedometer reported an error")
            if state == "#summary":
                break
            print(progress, flush=True)
        else:
            raise TimeoutError("Speedometer did not finish")
        # One iteration at a time stays below the MCP result size limit.
        count = self.evaluate("benchmarkClient._measuredValuesList.length")
        require(count == ITERATIONS, "Unexpected iteration count")
        rows = [
            json.loads(self.evaluate(f"JSON.stringify(benchmarkClient._measuredValuesList[{i}])"))
            for i in range(count)
        ]
        image = base64.b64decode(self.call("screenshot")["data"])
        (out / "screen.jpg").write_bytes(image)
        (out / "raw.json").write_text(json.dumps(rows, indent=2), encoding="utf8")
        return rows, dict(display=score, interval=delta, viewport=[width, height, scale])

    def check_focus(self):
        state = self.evaluate(
            '[document.visibilityState, document.hasFocus(), innerWidth, innerHeight, devicePixelRatio]'
        )
        require(state[:2] == ["visible", True], "Benchmark window lost focus")
        require(state[2:] == self.viewport, "Viewport changed during benchmark")


class Server(ThreadingHTTPServer):
    # Some pages request many scripts simultaneously. A short OS accept queue
    # can reset connections and leave part of a workload unloaded.
    request_queue_size = 128


class Page(SimpleHTTPRequestHandler):
    extensions_map = {
        **SimpleHTTPRequestHandler.extensions_map,
        ".js": "text/javascript",
        ".mjs": "text/javascript",
        ".wasm": "application/wasm",
    }

    def log_message(self, *args):
        pass


def capture_timeline(browser, out):
    # Read only after the normal run has finished, in small MCP messages.
    origin, count = browser.evaluate(
        '[performance.timeOrigin, performance.getEntriesByType("measure").length]'
    )
    entries = []
    for i in range(0, count, 40):
        entries += browser.evaluate(
            f'performance.getEntriesByType("measure").slice({i},{i+40})'
            '.map(e => [e.name, e.startTime, e.duration])'
        )
    require(count == len(entries), "Incomplete timing data")
    (out / "timeline.json").write_text(json.dumps([origin, entries]), encoding="utf8")
    print(f"Collected {count} performance measures after the last action")


def run(exe, source, out, *, left_monitor=False, compact=False, diagnostic=False):
    out.mkdir(parents=True, exist_ok=False)
    digest = hashlib.sha256(exe.read_bytes()).hexdigest()
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        expected = export(source, folder)

        def serve(*args):
            return Page(*args, directory=folder)

        with Server(("127.0.0.1", 0), serve) as server:
            threading.Thread(target=server.serve_forever, daemon=True).start()
            url = f"http://127.0.0.1:{server.server_port}/"
            env = os.environ.copy()
            for key in ("J8_ADAPTIVE_JIT", "J8_TRACE_JIT", "SANDERLING_SLOW_STEPS", "SANDERLING_PROCESSES"):
                env.pop(key, None)
            if diagnostic:
                env["SANDERLING_SLOW_STEPS"] = str((out / "steps.jsonl").resolve())
            command = [str(exe.resolve()), "--mcp", "--show"]
            if left_monitor:
                command.append("--left-monitor")
            try:
                with (out / "browser.log").open("wb") as log, subprocess.Popen(
                    command, env=env, stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE, stderr=log, text=True, encoding="utf8"
                ) as proc:
                    try:
                        browser = Browser(proc)
                        if compact:
                            from bench_window import compact_window
                            compact_window(proc.pid)
                        rows, info = browser.measure(url, out, compact=compact)
                        if diagnostic:
                            capture_timeline(browser, out)
                    finally:
                        proc.stdin.close()
                        try:
                            proc.wait(timeout=30)
                        except subprocess.TimeoutExpired as error:
                            proc.kill()
                            raise TimeoutError("Browser hung during shutdown") from error
            finally:
                server.shutdown()
    require(proc.returncode == 0, "Browser terminated unexpectedly")
    messages = (out / "browser.log").read_bytes()
    require(b"panicked at" not in messages, "Browser panic")
    require(b"network error:" not in messages, "Browser reported a network error")
    score = verify(rows, expected)
    require(abs(float(info["display"]) - score) < 0.055, "Browser and raw scores disagree")
    if diagnostic:
        print("Verified 580 actions in diagnostic mode. No score recorded.")
        return
    info.update(revision=REVISION, executable=exe.name, sha256=digest, score=score,
                left_monitor=left_monitor)
    (out / "score.json").write_text(json.dumps(info, indent=2), encoding="utf8")
    print(exe.name, info["display"], info["interval"], f"({score:.5f} from 580 actions)")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("source", type=Path, help="Local WebKit/Speedometer Git repository")
    parser.add_argument("output", type=Path, help="New directory for the results")
    parser.add_argument("--left-monitor", action="store_true",
                        help="Start the visible browser on the leftmost monitor")
    parser.add_argument("--compact", action="store_true",
                        help="Use an 850 x 650 viewport in the lower-left corner (Windows)")
    parser.add_argument("--diagnostic", action="store_true",
                        help="Log script steps and collect a timeline instead of a score")
    options = parser.parse_args()
    if options.compact and os.name != "nt":
        parser.error("--compact requires Windows")
    run(options.exe, options.source, options.output,
        left_monitor=options.left_monitor, compact=options.compact, diagnostic=options.diagnostic)
