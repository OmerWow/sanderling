"""Count busy native functions. Only keep the largest individual count per function."""
import collections
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys


def maxima(source):
    # For IR instrumentation the maximum can count loop iterations.
    # It does not measure elapsed time or give an exact invocation count.
    proc = subprocess.Popen([os.environ["READER"], "show", "--all-functions", "--counts", str(source)],
                            stdout=subprocess.PIPE, text=True, encoding="utf8", errors="replace")
    name = None
    result = collections.Counter()
    with proc:
        for line in proc.stdout:
            if line.startswith("  ") and not line.startswith("   ") and line.rstrip().endswith(":"):
                name = line.strip()[:-1]
            elif name and "Block counts: [" in line:
                value = max(map(int, re.findall(r"[0-9]+", line.split("[", 1)[1])), default=0)
                if value:
                    result[name] += value
                name = None
    if proc.returncode:
        raise RuntimeError(f"Reading {source.name} failed")
    return result


def readable(names):
    filt = shutil.which("llvm-cxxfilt")
    if not filt:
        return names
    # LLVM may prefix symbols of internal functions with their source path.
    items = [s[s.rfind(";")+1:] for s in names]
    request = "\n".join(items) + "\n"
    p = subprocess.run([filt], input=request, text=True, encoding="utf8",
                       errors="replace", capture_output=True)
    lines = p.stdout.splitlines()
    return lines if not p.returncode and len(lines) == len(names) else names


if __name__ == "__main__":
    src, out = map(Path, sys.argv[1:])
    files = sorted(src.glob("browser-*.profraw")) if src.is_dir() else [src]
    totals = collections.Counter()
    for path in files:
        if not path.stat().st_size:
            raise RuntimeError("Empty counter file")
        totals.update(maxima(path))
    if len(totals) < 1000:
        raise RuntimeError(f"Only {len(totals)} functions found in {len(files)} files")
    keys = sorted(totals, key=totals.get, reverse=True)
    labels = readable(keys)
    rows = [[totals[k], label, k] for k, label in zip(keys, labels, strict=True)]
    print(out.name, len(files), "files", len(rows), "functions")
    for count, label, _ in rows[:8]:
        print(count, label[:120])
    out.write_text(json.dumps(dict(files=len(files), functions=rows)), encoding="utf8")
