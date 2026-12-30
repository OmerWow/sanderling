"""Check macOS window startup, navigation, rendering and shutdown on a hosted VM."""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import threading
import time

from bench_speedometer import Browser, Page, Server


class TimedBrowser(Browser):
    def request(self, method, params):
        message = params.get("name", method)
        print("Request", message, flush=True)
        signal.alarm(40)
        try:
            result = super().request(method, params)
        finally:
            signal.alarm(0)
        print("Completed", message, flush=True)
        return result


def expired(*_):
    raise TimeoutError("Browser command did not finish within 40 seconds")


def inspect(executable, version, url):
    folder = Path("results") / version
    folder.mkdir()
    log = folder / "browser.log"
    print("Checking", version, flush=True)
    with log.open("wb") as err, subprocess.Popen(
        [executable, "--mcp", "--show"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=err, text=True, encoding="utf8",
    ) as p:
        try:
            browser = TimedBrowser(p)
            browser.call("open", url=url)
            time.sleep(1)
            state = browser.evaluate("[document.title, document.visibilityState, document.hasFocus(),"
                                     " innerWidth, innerHeight, devicePixelRatio, window.framesPainted]")
            print(version, state, flush=True)
            (folder / "state.json").write_text(json.dumps(state))
            image = browser.call("screenshot")["data"]
            print("Screenshot encoded bytes", len(image))
            ok = (state[:3] == ["Display probe", "visible", True] and
                    state[3] >= 850 and state[4] >= 650 and state[6] == 2 and bool(image))
        except Exception as exc:
            print(version, type(exc).__name__, str(exc)[:250], flush=True)
            if p.poll() is None:
                subprocess.run(["ps", "-p", str(p.pid), "-o", "pid,state,etime,%cpu,rss,comm"])
            ok = False
        finally:
            p.stdin.close()
            try:
                p.wait(timeout=12)
            except subprocess.TimeoutExpired:
                print("Window did not close", flush=True)
                p.kill()
                p.wait(timeout=10)
            print("Exit", p.returncode, log.read_text(errors="replace")[-1400:], flush=True)
    return ok and p.returncode == 0


if __name__ == "__main__":
    if sys.platform != "darwin" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        sys.exit("Use the hosted macOS display check")
    signal.signal(signal.SIGALRM, expired)
    folder = Path("display-probe")
    folder.mkdir()
    (folder / "index.html").write_text(
        "<title>Display probe</title><h1>Test window</h1><script>"
        "window.framesPainted = 0; requestAnimationFrame(() => {window.framesPainted++;"
        " requestAnimationFrame(() => {window.framesPainted++})})</script>")
    with Server(("127.0.0.1", 0), lambda *args: Page(*args, directory=folder)) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        url = f"http://127.0.0.1:{server.server_port}/"
        passed = [inspect(os.environ["APP" + v], v, url) for v in ("14", "22")]
        server.shutdown()
    if not all(passed):
        sys.exit("The hosted display check failed")
