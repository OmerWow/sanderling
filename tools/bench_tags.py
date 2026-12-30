"""Measure identical in-crate shape jobs on one disposable VM."""
import hashlib
import itertools
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SHAPE = Path("js/crates/j8framework/src/storage/shape.rs")
OUT = ROOT / "results"
REVISIONS = {"A":"f4be6d136c8759e46077047a65c9ca80095279c8","B":"99ae0a1a708a0544319ceecc15847a7179400605","C":"678376be9c309fb2e613e2182031933c812bcca8"}


def build(label, ref, original, bench):
    source = subprocess.check_output(["git", "show", ref + ":" + SHAPE.as_posix()])
    if label == "C" and source != original:
        raise RuntimeError("Expected the last shape revision in the checkout")
    SHAPE.write_bytes(source + b"\n" + bench)
    cmd = ["cargo", "test", "--manifest-path", "js/crates/j8framework/Cargo.toml",
           "--release", "-p", "j8framework", "-p", "j8executor", "--features",
           "j8framework/whole,hashbrown/default-hasher", "--lib", "--no-run", "--message-format=json"]
    proc = subprocess.run(cmd, stdout=subprocess.PIPE, text=True, encoding="utf8")
    exe = None
    for line in proc.stdout.splitlines():
        message = json.loads(line)
        if message.get("reason") == "compiler-message" and message["message"]["level"] == "error":
            print(message["message"]["rendered"], flush=True)
        if message.get("executable") and message["target"]["name"] == "j8framework" and message["profile"]["test"]:
            exe = Path(message["executable"])
    proc.check_returncode()
    if not exe:
        raise RuntimeError("Missing framework tests")
    target = ROOT / (label + ".exe")
    target.write_bytes(exe.read_bytes())
    subprocess.run([str(target)], check=True, timeout=120)
    return dict(revision=ref, source=hashlib.sha256(source).hexdigest(), sha256=hashlib.sha256(target.read_bytes()).hexdigest())


def sample(label):
    args = [str(ROOT / (label + ".exe")), "tag_bench::compare_tags", "--ignored", "--nocapture"]
    text = subprocess.check_output(args, text=True, encoding="utf8", timeout=90)
    if "1 passed" not in text:
        raise RuntimeError(text)
    values = {}
    for line in text.splitlines():
        if line.startswith("shape_bytes "):
            values["bytes"] = int(line.split()[1])
        elif line.startswith("series "):
            _, key, n, elapsed = line.split()
            values[key] = [int(n), int(elapsed)]
    if len(values) != 13:
        raise RuntimeError(text)
    return values


if __name__ == "__main__":
    if sys.platform != "win32" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        sys.exit("Use a disposable Windows VM.")
    os.chdir(ROOT)
    bench = (ROOT / "tools/bench_tags.rs").read_bytes()
    original = SHAPE.read_bytes().replace(b"\r\n", b"\n")
    try:
        builds = {k: build(k, ref, original, bench) for k, ref in REVISIONS.items()}
        (OUT / "builds.json").write_text(json.dumps(builds), encoding="utf8")
    finally:
        SHAPE.write_bytes(original)
    for label in REVISIONS:
        sample(label)
    with (OUT / "runs.jsonl").open("w", encoding="utf8") as rows:
        for i, order in enumerate(list(itertools.permutations("ABC")) * 2):
            for label in order:
                value = dict(round=i, label=label, measurements=sample(label))
                print(json.dumps(value), flush=True)
                print(json.dumps(value), file=rows, flush=True)
