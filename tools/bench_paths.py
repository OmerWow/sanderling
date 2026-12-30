"""Compare generated code on the same input, executing each mode separately."""
import os
from pathlib import Path
import subprocess
import sys

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
    sys.exit("Use the hosted Windows diagnostics job.")

src = Path("js/crates/j8cranelift/src")
for name in ["original", "headers"]:
    old = Path(name) / src / "tidy.rs"
    (src / (name + ".rs")).write_bytes(old.read_bytes())

lib = src / "lib.rs"
code = lib.read_text(encoding="utf8")
start = code.index("        tidy::tidy(&mut context.func, &marks.headers);")
stop = code.index("\n    }", start)
code = code[:start] + r"""
        use cranelift_codegen::ir::{Function, Opcode};
        static ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let selected: usize = std::env::var("J8_CASE").unwrap().parse().unwrap();
        let count = |f: &Function| {
            let mut n = [0usize; 3];
            for block in f.layout.blocks() {
                for inst in f.layout.block_insts(block) {
                    let op = f.dfg.insts[inst].opcode();
                    n[0] += usize::from(op == Opcode::Load && marks.headers.contains(&inst));
                    n[1] += usize::from(op == Opcode::Brif);
                    n[2] += usize::from(!f.layout.is_cold(block));
                }
            }
            n
        };
        let mut result = None;
        for mode in 0..3 {
            let mut trial = Context::new();
            trial.func = context.func.clone();
            match mode {
                0 => original::tidy(&mut trial.func),
                1 => headers::tidy(&mut trial.func, &marks.headers),
                _ => tidy::tidy(&mut trial.func, &marks.headers),
            }
            let [fields, tests, _] = count(&trial.func);
            tidy::unload(&mut trial.func);
            let [remaining, branches, hot] = count(&trial.func);
            cranelift_codegen::verify_function(&trial.func, &**isa).unwrap();
            let bytes = Self::finish(isa, &mut trial);
            println!("path,{selected},{id},{mode},{},{fields},{tests},{remaining},{branches},{hot},{}",
                job.source.code.insns.len(), bytes.as_ref().map_or(0, Vec::len));
            if selected == mode {
                result = bytes;
            }
        }
        Some((result?, entries))""" + code[stop:] + "\nmod original;\nmod headers;\n"
lib.write_text(code, encoding="utf8")

tool = Path("tools/bench_codegen.rs")
driver = tool.read_text(encoding="utf8")
anchor = "    for (script, expected) in ["
assert driver.count(anchor) == 1
driver = driver.replace(anchor, anchor + """
        (include_str!("../tests/j8-header-paths.js"), "paths ok"),
        (include_str!("../tests/j8-builtin-queries.js"), "queries ok"),
        (include_str!("../tests/j8-paired-calls.js"), "12288,8192,8192,4096"),
""")
tool.write_text(driver, encoding="utf8")
with Path("js/Cargo.toml").open("a", encoding="utf8") as manifest:
    manifest.write('\n[[bin]]\nname = "path-check"\npath = "../tools/bench_codegen.rs"\n')
target = Path("path-target").resolve()
subprocess.run(["cargo","build","--manifest-path","js/Cargo.toml","--target-dir",str(target),"--release",
                "-p","j8","-p","j8framework","--bin","path-check","--features",
                "j8/cranelift,j8framework/whole,hashbrown/default-hasher"], check=True)
with open("paths.csv","w",encoding="utf8") as f:
    for mode in range(3):
        subprocess.run([str(target/"release/path-check.exe")], stdout=f, env=dict(os.environ,J8_CASE=str(mode)),
                       timeout=360, check=True)
        print(f"All nine cases passed for mode {mode}")
rows = [s for s in Path("paths.csv").read_text().splitlines() if s.startswith("path,")]
assert len(rows) >= 9 and len(rows) % 3 == 0
print(len(rows)//3, "jobs compared")
