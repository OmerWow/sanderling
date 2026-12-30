"""Position only the benchmark's own Windows process before navigation."""

import ctypes as c
from ctypes import wintypes as w
import time


def compact_window(pid):
    """Place the minimum recommended 850 x 650 CSS viewport above the taskbar."""
    user = c.WinDLL("user32", use_last_error=True)
    callback = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)

    class Monitor(c.Structure):
        _fields_ = [("size", w.DWORD), ("bounds", w.RECT), ("work", w.RECT), ("flags", w.DWORD)]

    def api(name, returns, *args):
        fn = getattr(user, name)
        fn.restype = returns
        fn.argtypes = args
        return fn

    enum = api("EnumWindows", w.BOOL, callback, w.LPARAM)
    owner = api("GetWindowThreadProcessId", w.DWORD, w.HWND, c.POINTER(w.DWORD))
    visible = api("IsWindowVisible", w.BOOL, w.HWND)
    monitor = api("MonitorFromWindow", w.HANDLE, w.HWND, w.DWORD)
    get_info = api("GetMonitorInfoW", w.BOOL, w.HANDLE, c.POINTER(Monitor))
    get_dpi = api("GetDpiForWindow", w.UINT, w.HWND)
    get_rect = api("GetWindowRect", w.BOOL, w.HWND, c.POINTER(w.RECT))
    get_client = api("GetClientRect", w.BOOL, w.HWND, c.POINTER(w.RECT))
    position = api("SetWindowPos", w.BOOL, w.HWND, w.HWND, c.c_int, c.c_int, c.c_int, c.c_int, w.UINT)
    dpi_context = api("SetThreadDpiAwarenessContext", w.HANDLE, w.HANDLE)
    handles = []

    @callback
    def collect(hwnd, _):
        number = w.DWORD()
        if owner(hwnd, c.byref(number)) and number.value == pid and visible(hwnd):
            rect = w.RECT()
            if get_client(hwnd, c.byref(rect)) and rect.right > 0 and rect.bottom > 0:
                handles.append(hwnd)
        return True

    previous = dpi_context(-4)  # Per-monitor DPI awareness for physical window coordinates.
    try:
        for _ in range(60):
            enum(collect, 0)
            if handles:
                break
            time.sleep(0.05)
        if len(handles) != 1:
            raise RuntimeError("Expected one visible window for the benchmark process")
        hwnd = handles[0]
        info = Monitor()
        info.size = c.sizeof(info)
        outer, client = w.RECT(), w.RECT()
        if not (get_info(monitor(hwnd, 0), c.byref(info)) and
                get_rect(hwnd, c.byref(outer)) and get_client(hwnd, c.byref(client))):
            raise c.WinError(c.get_last_error())
        scale = get_dpi(hwnd) / 96
        width = round(850 * scale) + outer.right - outer.left - client.right
        height = round(650 * scale) + outer.bottom - outer.top - client.bottom
        area = info.work
        if not scale or width > area.right - area.left or height > area.bottom - area.top:
            raise RuntimeError("The display cannot fit the recommended viewport")
        # Keep the current z-order and activation state.
        if not position(hwnd, None, area.left, area.bottom - height, width, height, 0x0014):
            raise c.WinError(c.get_last_error())
        return hwnd
    finally:
        if previous:
            dpi_context(previous)
