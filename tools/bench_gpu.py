"""Verify the renderer outside measured sessions on the Windows T4 VM."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import threading

from bench_speedometer import Browser
from bench_window import compact_window


class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"<!doctype html><title>Graphics check</title><canvas></canvas>"
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def inspect(exe, label, url):
    log = Path("results") / f"renderer-{label}.log"
    env = dict(os.environ, RUST_LOG="warn,paint::painter=info")
    with log.open("wb") as err, subprocess.Popen(
        [str(exe.resolve()), "--mcp", "--show"], stdin=subprocess.PIPE,
        stdout=subprocess.PIPE, stderr=err, env=env, text=True, encoding="utf8"
    ) as proc:
        try:
            browser = Browser(proc)
            compact_window(proc.pid)
            browser.call("open", url=url)
            details = browser.evaluate("""(() => {
                const gl = document.createElement("canvas").getContext("webgl");
                const ext = gl && gl.getExtension("WEBGL_debug_renderer_info");
                return {
                    title: document.title,
                    webgl: ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : null,
                    vendor: ext ? gl.getParameter(ext.UNMASKED_VENDOR_WEBGL) : null
                };
            })()""")
        finally:
            try:
                proc.stdin.close()
                proc.wait(timeout=12)
            except (OSError, subprocess.TimeoutExpired):
                proc.kill()
                raise
    if proc.returncode or details["title"] != "Graphics check":
        raise RuntimeError(f"{label} renderer check failed")
    messages = log.read_text(encoding="utf8", errors="replace")
    details["painter"] = re.findall(r"Running on (.+?) with OpenGL version", messages)
    print(label, details, flush=True)
    evidence = list(details["painter"])
    if details["webgl"]:
        evidence.append(details["webgl"])
    if not evidence or any(not re.search(r"\bT4\b", s, re.I) for s in evidence):
        raise RuntimeError(f"Could not confirm the T4 in {label}")
    return details


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
        sys.exit("Use a hosted Windows GPU job.")
    with ThreadingHTTPServer(("127.0.0.1", 0), Page) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        url = f"http://127.0.0.1:{server.server_port}/"
        builds = {"preview14": Path(os.environ["PREVIEW14"])}
        for key in ("checkpoint", "earlier", "pool"):
            builds[key] = Path("engines") / ("engine-" + key) / "sanderling.exe"
        try:
            for name, binary in builds.items():
                result = inspect(binary, name, url)
                Path(f"results/renderer-{name}.json").write_text(json.dumps(result), encoding="utf8")
        finally:
            server.shutdown()
