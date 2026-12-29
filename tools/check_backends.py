"""Check activation on local fixtures only. Never load or score Speedometer here."""

from http.server import HTTPServer
import os
from pathlib import Path
import subprocess
import sys
import threading

from bench_speedometer import Browser
from record_profile import LocalPage, MAIL


def check(label, url):
    exe = Path("engines") / ("engine-" + label) / "sanderling.exe"
    # The sandboxed page process does not inherit arbitrary environment
    # variables. Observe the same executable in the local recorder's mode.
    env = dict(os.environ, SANDERLING_PROCESSES="0", J8_TRACE_BACKENDS="1")
    log = Path("results") / (label + ".log")
    with log.open("wb") as err, subprocess.Popen(
        [str(exe.resolve()), "--mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=err, env=env, encoding="utf8", text=True,
    ) as proc:
        try:
            browser = Browser(proc)
            for visit in range(4):
                browser.call("open", url=url+"tiers")
                if browser.evaluate("document.title") != "tiers ok":
                    raise ValueError(f"{label} failed on load {visit}")
                for _ in range(6):
                    if browser.evaluate("window.checkTiers()") != "tiers ok":
                        raise ValueError(f"{label} tier check failed")
                browser.call("open", url=url+"mail")
                for i in range(18):
                    if browser.evaluate(f"edit({i})") is not True:
                        raise ValueError(f"{label} mailbox edit failed")
                print(label, visit, "passed", flush=True)
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=30)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise
    text = log.read_text(encoding="utf8", errors="replace")
    if proc.returncode or "panicked at" in text:
        raise RuntimeError(f"{label} failed to exit normally")
    found = [kind for kind in ("page", "reusable") if f"J8 compiled optimized {kind} code" in text]
    print(label, "observed", found, flush=True)
    return found


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
        sys.exit("Only run in the Windows diagnostic workflow")
    with HTTPServer(("127.0.0.1", 0), LocalPage) as server:
        script = Path(__file__).resolve().parents[1] / "tests" / "j8-recompiled.js"
        server.pages = {
            "/tiers": (b"<!doctype html><meta charset=utf-8><title>Loading</title><body><script>"
                       + script.read_bytes() + b"</script>"),
            "/mail": MAIL,
        }
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            results = {label: check(label, f"http://127.0.0.1:{server.server_port}/")
                       for label in ("promoted", "reused")}
        finally:
            server.shutdown()
    if results != {"promoted": ["page"], "reused": ["page", "reusable"]}:
        raise ValueError(results)
