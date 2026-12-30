"""Check mixed bitmap and inline SVG allocations on the actual browser builds."""
import base64
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import threading
import time
import zlib

from bench_speedometer import Browser, require


class Images(BaseHTTPRequestHandler):
    def do_GET(self):
        def block(kind, data):
            return (struct.pack(">I", len(data)) + kind + data +
                    struct.pack(">I", zlib.crc32(kind+data)))
        match = re.fullmatch(r"/tile([0-9]+)\.png", self.path)
        if self.path == "/":
            data = (Path(__file__).resolve().parents[1] / "tests/pages/mixed-keys.html").read_bytes()
            mime = "text/html"
        elif match:
            shade = int(match[1])
            pixel = bytes((220, 40 + shade, 120))
            rows = (b"\0" + pixel * 4) * 4
            data = (b"\x89PNG\r\n\x1a\n" +
                    block(b"IHDR", struct.pack(">IIBBBBB", 4, 4, 8, 2, 0, 0, 0)) +
                    block(b"IDAT", zlib.compress(rows)) + block(b"IEND", b""))
            mime = "image/png"
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


class Server(ThreadingHTTPServer):
    request_queue_size = 128


def capture(exe, label, url):
    folder = Path("results/mixed") / label
    folder.mkdir(parents=True)
    frames = []
    windows = sys.platform == "win32"
    ext = "png" if windows else "jpg"
    if windows:
        from bench_clips import image, png
        from bench_window import compact_window
    with (folder / "browser.log").open("wb") as err, subprocess.Popen(
        [str(exe.resolve()), "--mcp", "--show"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=err, encoding="utf8", text=True,
    ) as p:
        try:
            browser = Browser(p)
            if windows:
                handle = compact_window(p.pid)
            browser.call("open", url=url)
            time.sleep(1)
            browser.viewport = browser.evaluate("[innerWidth,innerHeight,devicePixelRatio]")
            require(browser.viewport[0] >= 850 and browser.viewport[1] >= 650, "Fixture is clipped")
            if windows:
                require(browser.viewport == [850, 650, 1], "Unexpected window")
            def wait_images(n):
                for _ in range(40):
                    if browser.evaluate("Array.from(document.images).filter(x => x.complete && x.naturalWidth === 4).length") == n:
                        return
                    time.sleep(.15)
                raise RuntimeError("Missing bitmap")
            wait_images(8)
            for stage, (count, images) in enumerate(((104, 8), (160, 88), (244, 44))):
                browser.check_focus()
                require(browser.evaluate(f"change({stage})") == count, "Unexpected element count")
                wait_images(images)
                geometry = json.loads(browser.evaluate("geometry()"))
                require(len(geometry)==count, "Missing geometry")
                for i, (name, x, y, w, h, hit, color) in enumerate(geometry):
                    require([x,y,w,h,hit] == [19+i%20*40,19+i//20*40,34,34,True], f"Wrong box {name}")
                time.sleep(1)
                def grab():
                    if windows:
                        # The second set removes all of the original teal cells.
                        return image(handle, p.pid, cell="90e1ba")
                    return base64.b64decode(browser.call("screenshot")["data"], validate=True)
                first = grab()
                time.sleep(.4)
                frame = grab()
                require(frame==first, "Frame did not settle")
                (folder / f"{stage}.json").write_text(json.dumps(geometry), encoding="utf8")
                encoded = png(frame) if windows else frame
                (folder / f"{stage}.{ext}").write_bytes(encoded)
                if windows:
                    for name,x,y,w,h,hit,color in geometry:
                        pos=3*(850*(int(y)+17)+int(x)+17)
                        rgb=(bytes((220,40+int(name[6:]),120)) if name.startswith("bitmap")
                             else bytes.fromhex(color[1:]))
                        require(frame[pos:pos+3]==rgb, f"Wrong image at {name}: {frame[pos:pos+3].hex()} vs {rgb.hex()}")
                frames.append(encoded)
                print(label, stage, count, hashlib.sha256(encoded).hexdigest(), flush=True)
        finally:
            p.stdin.close()
            try:
                p.wait(timeout=30)
            except subprocess.TimeoutExpired:
                p.kill()
                raise
    require(len(set(frames)) == 3 and p.returncode == 0 and b"panicked at" not in
            (folder / "browser.log").read_bytes(), f"Failed on {label}")
    return folder


def compare(apps):
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        sys.exit("Use a hosted VM")
    with Server(("127.0.0.1", 0), Images) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            folders = [capture(exe, label, f"http://127.0.0.1:{server.server_port}/") for label, exe in apps.items()]
            for stage in range(3):
                for ext in ("json", "png" if sys.platform == "win32" else "jpg"):
                    require(len({(p/f"{stage}.{ext}").read_bytes() for p in folders})==1,
                            f"{ext} changed at stage {stage}")
        finally:
            server.shutdown()


if __name__ == "__main__":
    from bench_windows import LABELS
    compare({LABELS[k]: Path("engines")/("engine-"+LABELS[k])/"sanderling.exe" for k in "ABC"})
