"""Check the exact benchmark binaries against JS, DOM and rendering cases."""

import base64
import hashlib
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
    ("j8-loop-helpers.js", "helpers ok"),
    ("j8-call-windows.js", "windows ok"),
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
        stderr=err, encoding="utf8", text=True, env=dict(os.environ, J8_TRACE_BACKENDS="1"),
    ) as proc:
        try:
            browser = Browser(proc)
            for visit in range(6):
                browser.call("open", url=url + "tiers" + str(visit))
                if browser.evaluate("document.title") != "tiers ok":
                    raise ValueError(f"{label} failed on script load {visit}")
                for attempt in range(3):
                    if browser.evaluate("window.checkTiers()") != "tiers ok":
                        raise ValueError(f"{label} failed on visit {visit}, attempt {attempt}")
                print(label, "tiers ok", visit, flush=True)
            for name, expected in CASES:
                browser.call("open", url=url)
                value = browser.evaluate((tests / name).read_text(encoding="utf-8-sig"))
                print(label, name, json.dumps(value), flush=True)
                if value != expected:
                    raise ValueError(f"{label} {name} returned {value!r}")
            browser.call("open", url=url)
            observed = json.loads(browser.evaluate(
                (tests / "dom-notifications.js").read_text(encoding="utf-8-sig")
            ))
            print(label, observed, flush=True)
            if (observed["calls"] != ["alone", "a", "b-yes"] or
                    observed["order"][4:6] != ["+last", "+first"] or
                    sorted(observed["order"][6:]) != ["-first", "-last"]):
                raise ValueError(f"Unexpected notification sequence on {label}")
            snapshot = Path("results") / f"{label}-notifications.json"
            snapshot.write_text(json.dumps(observed), encoding="utf8")
            if observed != json.loads(snapshot.with_name(
                    f"{LABELS['A']}-notifications.json").read_bytes()):
                raise ValueError("Different notification order")
            browser.call("open", url=url)
            state = json.loads(browser.evaluate(
                (tests / "dom-parser-roots.js").read_text(encoding="utf-8-sig")
            ))
            image = base64.b64decode(browser.call("screenshot")["data"], validate=True)
            geometry = json.loads(browser.evaluate("""JSON.stringify(Array.from(document.body.querySelectorAll("*"), el => {
    const b = el.getBoundingClientRect();
    const s = getComputedStyle(el);
    return [el.tagName, b.x, b.y, b.width, b.height, s.color, s.borderLeftWidth];
}))"""))
            if len(geometry) < 30 or len(image) < 5000 or not image.startswith(b"\xff\xd8"):
                raise ValueError("Incomplete render")
            capture = json.dumps([state, geometry], indent=2).encode("utf8")
            for ext, data in (("json", capture), ("jpg", image)):
                file = Path("results") / f"{label}-fragment.{ext}"
                file.write_bytes(data)
                print(file, hashlib.sha256(data).hexdigest(), flush=True)
                if label != LABELS["A"]:
                    stock = file.with_name(f"{LABELS['A']}-fragment.{ext}")
                    if stock.read_bytes() != data:
                        raise ValueError(f"{file} differs from {stock}")
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=30)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise
    if proc.returncode or b"panicked at" in log.read_bytes():
        raise RuntimeError(f"{label} failed to exit normally")
    for line in log.read_text(encoding="utf8", errors="replace").splitlines():
        if "J8 compiled optimized" in line:
            print(label, line, flush=True)


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
        sys.exit("Run these checks in the Windows benchmark workflow.")
    with HTTPServer(("127.0.0.1", 0), Page) as server:
        server.pages = {"/": b"<!doctype html><title>Property checks</title><body></body>"}
        script = Path(__file__).resolve().parents[1] / "tests" / "j8-recompiled.js"
        page = (b"<!doctype html><meta charset=utf-8><title>Loading</title><body><script>"
                + script.read_bytes() + b"</script>")
        for visit in range(6):
            server.pages[f"/tiers{visit}"] = page
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            for key in "ABC":
                check(LABELS[key], f"http://127.0.0.1:{server.server_port}/")
        finally:
            server.shutdown()
