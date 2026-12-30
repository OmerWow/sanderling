"""Check builtin selection with page-specific assumptions disabled on a separate VM."""
import os
from pathlib import Path
import subprocess
import sys

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
    sys.exit("Use the diagnostic job on a disposable Windows runner.")

# Count only generated guards, never a benchmark score. The browser builds
# on other VMs use the unmodified sources and standard runtime options.
src = Path("js/crates/j8cranelift/src/script.rs")
text = src.read_text(encoding="utf8")
entry = "    fn ask_map(&mut self, w: Insn, asks: Asks, callee: Value, ret: usize, other: Block) -> Option<()> {"
assert text.count(entry) == 1
src.write_text(text.replace(entry, entry + """
        if !self.source.guesses() {
            std::println!("guard {asks:?}");
        }
"""), encoding="utf8")

tool = Path("tools/bench_codegen.rs")
text = tool.read_text(encoding="utf8")
head = text.index("    for (script, expected) in [")
tail = text.index("    ] {", head)
tool.write_text(text[:head] + """
    j8::executor::set_trusts(false);
    for (script, expected) in [
        (include_str!("../tests/j8-builtin-queries.js"), "queries ok"),
""" + text[tail:], encoding="utf8")

with Path("js/Cargo.toml").open("a", encoding="utf8") as manifest:
    manifest.write('\n[[bin]]\nname = "query-check"\npath = "../tools/bench_codegen.rs"\n')
target = Path("target/query").resolve()
subprocess.run(["cargo", "build", "--manifest-path", "js/Cargo.toml", "--target-dir", str(target), "--release",
                "-p", "j8", "-p", "j8framework", "--bin", "query-check", "--features",
                "j8/cranelift,j8framework/whole,hashbrown/default-hasher"], check=True)
result = subprocess.run([str(target/"release/query-check.exe")], stdout=subprocess.PIPE, text=True, timeout=120)
print(result.stdout, flush=True)
result.check_returncode()
guards = {line[6:] for line in result.stdout.splitlines() if line.startswith("guard ")}
assert "HasOwnCalled" in guards, guards
assert guards.intersection({"MapHas", "MapGet", "SetHas", "IsArray"}), guards
print("Verified the query fixture and generated guards", sorted(guards))
