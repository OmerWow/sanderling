"""Interactive developer console for Sanderling. Requires Python 3.9+."""

import argparse
import base64
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

HELP = """Enter JavaScript to run it in the current page. Up arrow recalls previous lines.
:open URL             Navigate, including localhost:PORT
:inspect SELECTOR     First match, dimensions and computed CSS
:overflow             Boxes outside the horizontal viewport (first 20)
:shot FILE.jpg        Save a JPEG without overwriting an existing file
:tools                List the browser's commands
:NAME [JSON]          Call a tool, e.g. :read or :click {"element":12}
:help                 Show this list
:quit                 Close this temporary browser"""

INSPECT = """
(selector => {
    const matches = document.querySelectorAll(selector);
    const el = matches[0];
    if (!el) return {matches: 0};
    const {x, y, width, height} = el.getBoundingClientRect();
    const s = getComputedStyle(el);
    return {
        matches: matches.length, tag: el.localName, id: el.id,
        box: {x, y, width, height}, display: s.display, position: s.position,
        boxSizing: s.boxSizing, margin: s.margin, padding: s.padding,
        overflow: s.overflow, color: s.color, background: s.backgroundColor,
        font: s.fontFamily, size: s.fontSize
    };
})
"""

OVERFLOW = """
(() => {
    const root = document.documentElement;
    const viewport = root.clientWidth;
    const boxes = [];
    for (const el of document.querySelectorAll('body, body *')) {
        const {left, right, width} = el.getBoundingClientRect();
        if (!width || (left >= 0 && right <= viewport)) continue;
        boxes.push({tag: el.localName, id: el.id, classes: el.getAttribute('class'),
                    left, right, width});
        if (boxes.length === 20) break;
    }
    return {viewport, pageWidth: root.scrollWidth, boxes};
})()
"""


def display(text):
    # Page text can contain terminal escape sequences.
    print(''.join(c if c.isprintable() or c in '\n\t' else ascii(c)[1:-1] for c in text))


class Browser:
    def __init__(self, process):
        self.process = process
        self.serial = 0

    def request(self, method, **params):
        self.serial += 1
        message = {"jsonrpc": "2.0", "id": self.serial, "method": method,
                   "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"},
                              **params}}
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()
        while line := self.process.stdout.readline():
            reply = json.loads(line)
            if "id" not in reply:
                continue
            if reply["id"] != self.serial:
                raise RuntimeError("Unexpected reply from Sanderling")
            if "error" in reply:
                raise ValueError(reply["error"]["message"])
            return reply["result"]
        raise RuntimeError("Sanderling closed")

    def run(self, line):
        command, _, arg = line.partition(" ")
        arg = arg.strip()
        if command == ":help":
            print(HELP)
            return
        if command == ":tools":
            for tool in self.request("tools/list")["tools"]:
                display(f":{tool['name']}  {tool['description']}")
            return
        if command == ":open":
            name, args = "open", {"url": arg}
        elif command == ":shot":
            if Path(arg).suffix.lower() not in (".jpg", ".jpeg"):
                raise ValueError("Use :shot FILE.jpg")
            name, args = "screenshot", {}
        elif command == ":inspect":
            name, args = "evaluate", {"script": INSPECT + "(" + json.dumps(arg) + ")"}
        elif command == ":overflow":
            name, args = "evaluate", {"script": OVERFLOW}
        elif command.startswith(":"):
            name, args = command[1:], json.loads(arg or "{}")
            if name == "screenshot":
                raise ValueError("Use :shot FILE.jpg")
        else:
            name, args = "evaluate", {"script": line}

        result = self.request("tools/call", name=name, arguments=args)
        for item in result["content"]:
            if item["type"] == "image" and command == ":shot":
                data = base64.b64decode(item["data"], validate=True)
                with open(arg, "xb") as file:
                    file.write(data)
                display(f"Saved {arg}")
            elif item["type"] == "text":
                text = item["text"]
                if name == "evaluate" and not result["isError"]:
                    # Successful evaluations contain JSON inside a pair of page markers.
                    try:
                        value = json.loads("\n".join(text.split("\n")[1:-1]))
                        text = json.dumps(value, ensure_ascii=False, indent=2)
                    except ValueError:
                        pass  # Keep truncated results intact.
                display(text)


def default_browser():
    installed = shutil.which("sanderling")
    if installed:
        return installed
    if os.name == "nt" and "LOCALAPPDATA" in os.environ:
        launcher = Path(os.environ["LOCALAPPDATA"]) / "Programs/Sanderling/sanderling.exe"
        if launcher.is_file():
            return str(launcher)
    return "sanderling"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url", nargs="?")
    parser.add_argument("--browser", default=default_browser(), help="path to the executable")
    parser.add_argument("--show", action="store_true", help="show the temporary browser")
    options = parser.parse_args()
    if os.name != "nt" and sys.stdin.isatty():
        try:
            import readline  # Enable in-memory history where available.
        except ImportError:
            pass
    command = [options.browser, "--mcp"]
    if options.show:
        command.append("--show")
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          encoding="utf-8") as process:
        try:
            browser = Browser(process)
            print("Sanderling | temporary profile | :help for commands")
            if options.url:
                browser.run(":open " + options.url)
            while True:
                line = input("js> ").strip()
                if line == ":quit":
                    break
                if line:
                    try:
                        browser.run(line)
                    except (ValueError, OSError) as error:
                        display(str(error))
        except (EOFError, KeyboardInterrupt):
            print()
        finally:
            process.stdin.close()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, ValueError) as error:
        sys.exit(str(error))
