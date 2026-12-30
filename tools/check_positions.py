"""Test three J8 builds on the same disposable VM. No Speedometer scores here."""
import json, os, shutil, subprocess, sys
from pathlib import Path

if os.getenv("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
    sys.exit("Only for the GitHub-hosted VM")

out = Path("results")
out.mkdir()
package = Path("js/crates/j8executor")
tests = package / "tests"
tests.mkdir(exist_ok=True)
for src in [*Path("js/tests").glob("late_names.*"), *Path("tests").glob("j8-*.js")]:
    shutil.copyfile(src, tests / src.name)
shutil.copyfile("tools/check_positions.rs", tests / "positions.rs")
revisions = {
    "A": "1fb6b1af921c432d2b70338aef308caa4249c240",
    "B": "f2f2601da66254334912e752c4ffdde504085b8c",
    "C": "9966dfa1d720041fe8faaafad13198f81db635ca",
}
env = dict(os.environ, J8_TAIL_CALLS="1")
cmd = ["cargo", "test", "--release", "--manifest-path", "js/crates/j8framework/Cargo.toml",
       "-p", "j8framework", "-p", "j8executor", "--features", "j8framework/whole,hashbrown/default-hasher"]
def capture(args, **kw):
    return subprocess.check_output(args, text=True, encoding="utf8", timeout=180, **kw).splitlines()
traces = []
for key, rev in revisions.items():
    print("Checking", key, rev)
    subprocess.run(["git", "restore", "--source=" + rev, "--", str(package / "src")], check=True)
    subprocess.run(["git", "diff", "--exit-code", rev, "--", str(package / "src")], check=True)
    subprocess.run([*cmd, "--lib", "--test", "late_names", "--no-run"], env=env, check=True)
    subprocess.run([*cmd, "--lib", "--test", "late_names"], env=env, check=True, timeout=90)
    artifacts = [json.loads(s) for s in capture([*cmd, "--no-run", "--test", "positions",
                                                 "--message-format=json-render-diagnostics"], env=env)]
    path, = [a["executable"] for a in artifacts if a.get("executable") and a["target"]["name"]=="positions"]
    binary = out / (key + ".exe")
    shutil.copyfile(path, binary)
    check = capture([binary, "--nocapture", "--test-threads=1"], env=env)
    print("\n".join(check))
    trace, = [x.split("TRACE ",1)[1] for x in check if "TRACE " in x]
    traces.append(trace)
    assert traces[0]==trace
    if key=="C":
        subprocess.run([*cmd, "--test", "positions"], env=dict(env,J8_TAIL_CALLS="0"), check=True, timeout=300)
(out/"traces.json").write_text(json.dumps([revisions,traces]),encoding="utf8")
orders = ["ABC","CBA","BCA","ACB","CAB","BAC"] * 3
with (out/"times.jsonl").open("w",encoding="utf8") as fp:
    for i, order in enumerate(orders):
        for key in order:
            lines = capture([out/(key+".exe"), "--exact", "dispatch", "--test-threads=1", "--nocapture"],env=env)
            samples = [int(s.split("OBS ",1)[1].split()[0]) for s in lines if "OBS " in s]
            assert len(samples)==6 and min(samples)>0
            print(json.dumps([i,key,samples]), file=fp, flush=True)
