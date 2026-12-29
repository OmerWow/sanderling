"""Resolve the browser's own sample offsets against the same build's linker map."""

import bisect
import collections
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess


def function_ranges(path):
    # Windows x64 unwind records have exact start and end offsets for non-leaf
    # functions. Don't attribute a sample to a preceding unrelated public name.
    with path.open("rb") as exe:
        def read_at(offset, fmt):
            exe.seek(offset)
            return struct.unpack(fmt, exe.read(struct.calcsize(fmt)))
        nt, = read_at(60, "<I")
        signature, machine, n, optional = read_at(nt, "<4sHH12xH")
        assert signature == b"PE\0\0" and machine == 0x8664
        start = nt + 24
        image, = read_at(start + 24, "<Q")
        rva, size = read_at(start + 112 + 3 * 8, "<II")
        for i in range(n):
            addr, length, data = read_at(start + optional + i * 40 + 12, "<III")
            if addr <= rva and rva + size <= addr + length:
                exe.seek(data + rva - addr)
                ranges = [(lo, hi) for lo, hi, _ in struct.iter_unpack("<III", exe.read(size))]
                return image, sorted(ranges)
    raise ValueError("Missing x64 unwind data")


def resolve(path, image, ranges, seen):
    by_start = collections.defaultdict(set)
    pattern = re.compile(r"^\s*[0-9a-f]+:[0-9a-f]+\s+(\S+)\s+([0-9a-f]{8,16})\s+f\b", re.I)
    with path.open(encoding="utf8", errors="replace") as stream:
        for line in stream:
            match = pattern.match(line)
            if match:
                offset = int(match[2], 16) - image
                by_start[offset].add(match[1])
    print(len(by_start), "unique symbol locations,", len(ranges), "unwind ranges")
    starts = sorted(by_start)
    rows = {}
    for pc in seen:
        if pc < 4:
            continue
        i = bisect.bisect_right(ranges, (pc, 2**32)) - 1
        if i >= 0 and pc < ranges[i][1]:
            begin, end = ranges[i]
            kind = "range"
        else:
            j = bisect.bisect_right(starts, pc) - 1
            if j < 0 or pc - starts[j] >= 512 or (i >= 0 and starts[j] < ranges[i][1]):
                continue
            begin, end = starts[j], None
            kind = "nearest"
        if begin in by_start:
            rows[pc] = {"match": kind, "start": begin, "end": end,
                        "names": sorted(by_start[begin])[:8], "aliases": len(by_start[begin])}
    return rows


def demangle(rows):
    filt = shutil.which("llvm-cxxfilt") or os.path.expandvars(r"%ProgramFiles%\LLVM\bin\llvm-cxxfilt.exe")
    if not Path(filt).is_file():
        return
    names = sorted({name for record in rows.values() for name in record["names"]})
    decoded = subprocess.run([filt], text=True, encoding="utf8", errors="replace",
                             input="\n".join(names) + "\n", capture_output=True, timeout=90)
    if decoded.returncode == 0 and len(decoded.stdout.splitlines()) == len(names):
        index = dict(zip(names, decoded.stdout.splitlines()))
        for record in rows.values():
            record["labels"] = [index[n] for n in record["names"]]


if __name__ == "__main__":
    folder = Path("engines/engine-trace")
    output = Path("results")
    log = (output / "phases/browser.log").read_text(encoding="utf8", errors="replace")
    counts = collections.Counter(int(k) for k in re.findall(r"\d{15,17},[12],(\d+)", log))
    image, ranges = function_ranges(folder / "sanderling.exe")
    rows = resolve(folder / "browser.map", image, ranges, counts)
    demangle(rows)
    (output / "symbols.json").write_text(json.dumps(rows), encoding="utf8")
    mapped = sum(n for pc, n in counts.items() if pc in rows)
    native = sum(n for pc, n in counts.items() if pc >= 4)
    print(mapped, "of", native, "main image samples symbolized")
    if not rows or native < 500:
        raise ValueError("Insufficient samples or symbols")
