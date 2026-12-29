"""Check the exact benchmark binaries against property and call cases."""

import json
import os
from pathlib import Path
import subprocess
import sys
import threading
from http.server import HTTPServer

from bench_jit import Page
from bench_speedometer import Browser
from bench_windows import LABELS


CASES = [
    ("j8-string-conversion.js", "conversion ok"),
    ("j8-paired-calls.js", [12288, 8192, 8192, 4096]),
    ("j8-property-keys.js", "keys ok"),
    ("j8-fast-paths.js", [98800, 4701, 2000, 12000]),
    ("j8-dispatch.js", [16384, 8192, 2048, 16444, 58691878]),
    ("j8-cold.js", 112687500),
    ("j8-host-strings.js", "strings ok"),
    ("dom-insertion.js", "insertion ok"),
]


def check(label, url):
    build = Path("engines") / ("engine-" + label) / "sanderling.exe"
    log = Path("results") / (label + "-checks.log")
    tests = Path(__file__).resolve().parents[1] / "tests"
    with log.open("wb") as err, subprocess.Popen(
        [str(build.resolve()), "--mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=err, encoding="utf8", text=True,
    ) as proc:
        try:
            browser = Browser(proc)
            for name, expected in CASES:
                browser.call("open", url=url)
                value = browser.evaluate((tests / name).read_text(encoding="utf-8-sig"))
                print(label, name, json.dumps(value), flush=True)
                if value != expected:
                    raise ValueError(f"{label} {name} returned {value!r}")
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=30)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise
    if proc.returncode or b"panicked at" in log.read_bytes():
        raise RuntimeError(f"{label} failed to exit normally")


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
        sys.exit("Run these checks in the Windows benchmark workflow.")
    with HTTPServer(("127.0.0.1", 0), Page) as server:
        server.pages = {"/": b"<!doctype html><title>Property checks</title><body></body>"}
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            for key in "ABC":
                check(LABELS[key], f"http://127.0.0.1:{server.server_port}/")
        finally:
            server.shutdown()
