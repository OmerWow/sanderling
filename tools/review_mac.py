"""Check the Mac comparison, including the original job's viewport rejection."""

import argparse
import csv
import json
import math
from pathlib import Path
import statistics
import struct
import tempfile

from bench_speedometer import REVISION, export, require, verify


ORDER = ("preview14", "pr22", "svg22", "wake22")
DIGESTS = {
    "preview14": "3f8b37dd13a5e5fca7912b5a3ffb3aa83746b53783bf8f87232637fe26a0ce71",
    "pr22": "00a69dd34e79b6b2249454e111665a4b350167dfbdf358fa7f41a0a6d51fa196",
    "svg22": "5e9c64e4f523a7ee0d679462bbd3e1eb27708929031936da2270a1dacc3c9a9f",
    "wake22": "2cedc4a085c7b441801090fc374cbb220aa80ab17ade5795d89c8f6bfe50144c",
}
SOURCE = Path(__file__).resolve().parents[1] / "docs" / "speedometer-22-mac.csv"


def jpeg_size(data):
    # The browser writes baseline JPEGs with an 8-bit SOF0 marker.
    require(data.startswith(b"\xff\xd8") and data.endswith(b"\xff\xd9"), "Incomplete JPEG")
    at = data.index(b"\xff\xc0") + 4
    depth, height, width = struct.unpack_from(">BHH", data, at)
    require(depth == 8, "Unexpected JPEG depth")
    return width, height


def check_fixture(folder):
    images = set()
    for i, count in enumerate((104, 160, 244)):
        paths = [folder / "mixed" / name / str(i) for name in ORDER[1:]]
        frames = {p.with_suffix(".jpg").read_bytes() for p in paths}
        geometry = {p.with_suffix(".json").read_bytes() for p in paths}
        require(len(frames) == len(geometry) == 1, "Mixed frame mismatch")
        data = frames.pop()
        require(jpeg_size(data) == (1024, 656), "Unexpected image fixture size")
        images.add(data)
        boxes = json.loads(geometry.pop())
        require(len(boxes) == count, "Wrong image count")
        for j, (_, x, y, w, h, hit, _) in enumerate(boxes):
            require((x, y, w, h) == (19 + j % 20 * 40, 19 + j // 20 * 40, 34, 34) and hit,
                    "Image box or hit target changed")
    require(len(images) == 3, "Repeated frame")


def check_raw(folder, expected, key, iterations):
    number, _, label = key
    directory = folder / f"round-{number}-{label}"
    info = json.loads((directory / "score.json").read_bytes())
    require(info["revision"] == REVISION and info["sha256"] == DIGESTS[label], "Source changed")
    require(info["viewport"] == [1024, 653, 1], "Benchmark window changed")
    require(jpeg_size((directory / "screen.jpg").read_bytes()) == (1024, 653), "Wrong capture")
    log = (directory / "browser.log").read_bytes()
    require(b"panicked at" not in log and b"network error:" not in log, "Browser error")
    rows = json.loads((directory / "raw.json").read_bytes())
    score = verify(rows, expected)
    require([row["score"] for row in rows] == iterations, "CSV differs from the raw scores")
    require(math.isclose(score, info["score"]) and abs(float(info["display"]) - score) < .055,
            "Displayed or saved score disagrees with the action times")


def compare(folder=None, upstream=None):
    expected, records = None, None
    if folder is not None:
        with tempfile.TemporaryDirectory() as tmp:
            expected = export(upstream, Path(tmp))
        check_fixture(folder)
        records = json.loads((folder / "sessions.json").read_bytes())
        require(len(records) == 8 and not (folder / "summary.md").exists(), "Wrong job")
    with SOURCE.open(encoding="utf8", newline="") as stream:
        rows = list(csv.DictReader(stream))
    require(len(rows) == 8, "Missing or extra session")
    scores = {label: [] for label in ORDER}
    for i, row in enumerate(rows):
        number, position = i // 4 + 1, i % 4 + 1
        label = (ORDER if number == 1 else ORDER[::-1])[position - 1]
        key = (number, position, label)
        require((int(row["round"]), int(row["position"]), row["label"]) == key, "Wrong order")
        require(row["run"] == "52796037370" and row["status"] == "rechecked", "Wrong run")
        require(row["sha256"] == DIGESTS[label], "Wrong executable")
        values = [float(row[f"iteration_{j}"]) for j in range(1, 11)]
        require(all(math.isfinite(x) and x > 0 for x in values), "Invalid iteration")
        score = statistics.mean(values)
        require(math.isclose(score, float(row["score"]), rel_tol=1e-12), "Session mean changed")
        if records is not None:
            rec = records[i]
            require((rec["round"], rec["position"], rec["label"]) == key, "Unexpected record")
            require(rec["failure"] == "Viewport changed across sessions", "Other failure")
            check_raw(folder, expected, key, values)
        scores[label].append(score)
    if records is not None:
        print("Checked all 4,640 actions, 8 benchmark screens and 3 matching fixture states.\n")
    print("| Mac build | Round 1 | Round 2 | vs Preview 14 | vs PR 9 |")
    print("| --- | ---: | ---: | ---: | ---: |")
    for label, pair in scores.items():
        def delta(base):
            return statistics.geometric_mean(x / y for x, y in zip(pair, scores[base])) - 1
        print(f"| {label} | {pair[0]:.5f} | {pair[1]:.5f} | "
              f"{delta('preview14'):+.2%} | {delta('pr22'):+.2%} |")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--raw", nargs=2, type=Path, metavar=("ARTIFACT", "SPEEDOMETER"))
    args = parser.parse_args()
    compare(*(args.raw or ()))
