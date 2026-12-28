"""Run with python tools/test_console.py [path to sanderling]."""

import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from console import default_browser


class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b'<!doctype html><title>Layout test</title>'
                         b'<div id="wide" style="width:200vw">Example</div>')


def test_console(browser=None):
    with HTTPServer(("127.0.0.1", 0), Page) as server, tempfile.TemporaryDirectory() as tmp:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            shot = Path(tmp) / "test image.jpg"
            commands = [
                ":tools", ":read", ":inspect #wide", ":overflow",
                "document.querySelector('#wide').style.width = '50%'",
                ":overflow", ":inspect #missing", ":click {", "document.title",
                f":shot {shot}", f":shot {shot}", ":quit",
            ]
            result = subprocess.run(
                [sys.executable, str(Path(__file__).with_name("console.py").resolve()),
                 "--browser", browser or default_browser(), f"http://127.0.0.1:{server.server_port}/"],
                input="\n".join(commands) + "\n", encoding="utf-8",
                stdout=subprocess.PIPE, timeout=45, check=True,
            )
            out = result.stdout
            assert ":evaluate " in out and "Example" in out, out
            assert out.count('"id": "wide"') == 2, out
            assert '"boxes": []' in out and '"matches": 0' in out, out
            assert '"Layout test"' in out and "File exists" in out, out
            assert shot.read_bytes().startswith(b"\xff\xd8")
        finally:
            server.shutdown()


if __name__ == "__main__":
    test_console(str(Path(sys.argv[1]).resolve()) if len(sys.argv) > 1 else default_browser())
