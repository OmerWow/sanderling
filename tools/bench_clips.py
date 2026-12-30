"""Require exact client pixels and hit targets on the disposable Windows VM."""
import ctypes as c
from ctypes import wintypes as w
from http.server import HTTPServer
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import threading
import time
import zlib

from bench_jit import Page
from bench_speedometer import Browser
from bench_window import compact_window
from bench_windows import LABELS


def image(hwnd, pid, cell="195a70"):
    user, gdi = c.windll.user32, c.windll.gdi32
    owner = w.DWORD()
    handle = w.HWND(hwnd)
    bounds = w.RECT()
    if not user.GetWindowThreadProcessId(handle, c.byref(owner)) or owner.value != pid:
        raise RuntimeError("Wrong benchmark window")
    if not user.GetClientRect(handle, c.byref(bounds)) or (bounds.right, bounds.bottom) != (850, 650):
        raise RuntimeError("Unexpected client bounds")
    user.GetDC.restype = gdi.CreateCompatibleDC.restype = w.HDC
    gdi.CreateDIBSection.restype = gdi.SelectObject.restype = w.HANDLE
    dc = w.HDC(user.GetDC(handle))
    target = w.HDC(gdi.CreateCompatibleDC(dc))
    bits = c.c_void_p()
    width, height = 850, 650
    header = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
    bitmap = w.HANDLE(gdi.CreateDIBSection(dc, header, 0, c.byref(bits), None, 0))
    prev = w.HANDLE(gdi.SelectObject(target, bitmap))
    try:
        if not bits.value or not prev.value or not gdi.BitBlt(target, 0, 0, width, height, dc, 0, 0, 0xCC0020):
            raise RuntimeError("Cannot read client pixels")
        gdi.GdiFlush()
        bgra = c.string_at(bits, width * height * 4)
    finally:
        gdi.SelectObject(target, prev)
        gdi.DeleteObject(bitmap)
        gdi.DeleteDC(target)
        user.ReleaseDC(handle, dc)
    rgb = bytearray(width * height * 3)
    for channel in range(3):
        rgb[channel::3] = bgra[2-channel::4]
    if rgb[:3] != bytes.fromhex("15304c") or rgb.count(bytes.fromhex(cell)) < 1000:
        raise ValueError("Missing background or cell colors")
    return bytes(rgb)


def png(data):
    def chunk(key, raw):
        return struct.pack(">I", len(raw)) + key + raw + struct.pack(">I", zlib.crc32(key+raw))
    rows = b"".join(b"\0"+data[i:i+2550] for i in range(0, len(data), 2550))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 850, 650, 8, 2, 0, 0, 0)) +
            chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def capture(label, url):
    exe = Path("engines") / ("engine-" + label) / "sanderling.exe"
    folder = Path("results") / "clipping" / label
    folder.mkdir(parents=True)
    frames = []
    with (folder/"log.txt").open("wb") as log, subprocess.Popen(
        [str(exe.resolve()), "--mcp", "--show"], stdout=subprocess.PIPE, stdin=subprocess.PIPE,
        stderr=log, encoding="utf8", text=True,
    ) as proc:
        try:
            browser = Browser(proc)
            hwnd = compact_window(proc.pid)
            browser.call("open", url=url)
            time.sleep(1)
            browser.viewport = [850, 650, 1]
            for stage in range(3):
                browser.check_focus()
                result = json.loads(browser.evaluate(f"inspectFrame({stage})"))
                if result[0] != (0,211,61)[stage] or len(result[1]) != (45,45,42)[stage] or len(result[2]) != 340:
                    raise ValueError((stage, result[0], len(result[1]), len(result[2])))
                if len(set(result[2])) < 10:
                    raise RuntimeError("Too few distinct hit targets")
                time.sleep(0.55)
                first = image(hwnd, proc.pid)
                time.sleep(0.2)
                pixels = image(hwnd, proc.pid)
                if pixels != first:
                    raise RuntimeError("Frame still changing")
                frames.append(pixels)
                (folder / f"{stage}.png").write_bytes(png(pixels))
                (folder / f"{stage}.json").write_text(json.dumps(result), encoding="utf8")
                print(label, stage, hashlib.sha256(pixels).hexdigest(), flush=True)
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=30)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise
    if proc.returncode or b"panicked at" in (folder/"log.txt").read_bytes() or len(set(frames)) != 3:
        raise RuntimeError(label + " failed clipping checks")
    return folder


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
        sys.exit("Use the Windows VM.")
    with HTTPServer(("127.0.0.1", 0), Page) as server:
        server.pages = {"/": (Path(__file__).resolve().parents[1] / "tests/pages/clip-layers.html").read_bytes()}
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            folders = [capture(LABELS[k], f"http://127.0.0.1:{server.server_port}/") for k in "ABC"]
            for stage in range(3):
                for ext in ("png", "json"):
                    if len({(d / f"{stage}.{ext}").read_bytes() for d in folders}) != 1:
                        raise RuntimeError(f"Different {ext} output for frame {stage}")
        finally:
            server.shutdown()
