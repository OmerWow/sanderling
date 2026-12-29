"""Shows what macOS noted about programs that crashed: the thread, its functions, and the others.

    python3 packaging/macos/crash.py FILE.ips..."""

import json
import sys


def show(path):
    with open(path, encoding="utf-8") as file:
        file.readline()
        report = json.load(file)
    images = report.get("usedImages", [])
    print(f"=== {report.get('procName')} {report.get('captureTime')}")
    for name in ("exception", "termination", "vmRegionInfo", "asi", "lastExceptionBacktrace"):
        if report.get(name):
            print(f"{name}: {json.dumps(report[name])[:1500]}")
    for thread in sorted(report["threads"], key=lambda thread: not thread.get("triggered")):
        crashed = thread.get("triggered")
        name = thread.get("name") or thread.get("queue") or ""
        print(f"--- thread {thread.get('id')} {name}{' CRASHED' if crashed else ''}")
        frames = thread["frames"]
        names = [images[frame["imageIndex"]].get("name") for frame in frames if frame.get("imageIndex", -1) < len(images)]
        # Those that were in the same part of the system may have to do with it.
        for frame in frames[: 90 if crashed or "CoreFoundation" in names else 12]:
            image = images[frame["imageIndex"]] if frame.get("imageIndex", -1) < len(images) else {}
            symbol = frame.get("symbol", "?")
            print(
                f"  {image.get('name', '?')} +{frame.get('imageOffset', 0):#x} "
                f"{symbol[:260]} +{frame.get('symbolLocation', 0)}"
            )
        if crashed:
            state = thread.get("threadState", {})
            registers = [f"x{index}={part['value']:#x}" for index, part in enumerate(state.get("x", []))]
            registers += [
                f"{part}={state[part]['value']:#x}" for part in ("fp", "lr", "sp", "pc", "far", "esr") if part in state
            ]
            print("  " + " ".join(registers))
            memory = thread.get("instructionState") or report.get("instructionByteStream")
            if memory:
                print("  code: " + json.dumps(memory)[:700])


for path in sys.argv[1:]:
    show(path)
