"""Compile three portable property lookup paths with the same runtime feedback."""
import os
from pathlib import Path
import subprocess
import sys

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
    sys.exit("Use the hosted Windows diagnostics job.")

src = Path("js/crates/j8cranelift/src")
module = src / "script.rs"
snapshots = [(root / module).read_text(encoding="utf8") for root in (Path("original"), Path("native"), Path("."))]
def split(code):
    a = code.index("    fn find_other(")
    b = code.index("\n    }", a) + 6
    return code[:a], code[a:b], code[b:]
prefix, base, suffix = split(snapshots[0])
cases = []
for mode, code in enumerate(snapshots):
    before, path, after = split(code)
    assert (before, after) == (prefix, suffix)
    cases.append(path.replace("fn find_other(", f"fn find_other_{mode}("))
module.write_text(prefix + base.split("\n")[0] + """
        match MODE.get() {
            0 => self.find_other_0(x, ask, before),
            1 => self.find_other_1(x, ask, before),
            _ => self.find_other_2(x, ask, before),
        }
    }
""" + "\n".join(cases) + suffix + """
std::thread_local!(pub static MODE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
""", encoding="utf8")

# Prove the tested programs pass through the new helper, including hits in
# the shared table. Only the standalone diagnostic includes these counters.
executor = Path("js/crates/j8executor/src/machine.rs")
machine = executor.read_text(encoding="utf8")
anchor = "            if CACHED && let Some(o) = of.as_object()"
assert machine.count(anchor) == 1
machine = machine.replace(anchor, """            if CACHED { ATTEMPTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }
""" + anchor)
anchor = "                return value.bits();\n            }\n            exe.find_for(a, prepared, pc, of)"
assert machine.count(anchor) == 1
machine = machine.replace(anchor, """                HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
""" + anchor)
executor.write_text(machine + """
use std::sync::atomic::{AtomicUsize, Ordering as CountOrder};
static HITS: AtomicUsize = AtomicUsize::new(0);
static ATTEMPTS: AtomicUsize = AtomicUsize::new(0);
impl Helpers {
    pub fn probe_counts() -> (usize,usize) {
        (ATTEMPTS.load(CountOrder::Relaxed), HITS.load(CountOrder::Relaxed))
    }
}
""", encoding="utf8")

lib = src / "lib.rs"
code = lib.read_text(encoding="utf8")
start = code.index("    fn script(&mut self, isa: &OwnedTargetIsa, job: &MachineJob)")
stop = code.index("    fn finish(", start)
old = code[start:stop]
anchor = "        tidy::unload(&mut context.func);"
assert old.count(anchor)==1
trial = old.replace("fn script(", "fn trial(").replace("job: &MachineJob)", "job: &MachineJob, stats: Option<&mut [usize; 4]>)")
trial = trial.replace(anchor, anchor + r"""
        if let Some(stats) = stats {
            use cranelift_codegen::ir::Opcode;
            cranelift_codegen::verify_function(&context.func, &**isa).unwrap();
            for b in context.func.layout.blocks() {
                for inst in context.func.layout.block_insts(b) {
                    let op = context.func.dfg.insts[inst].opcode();
                    stats[usize::from(context.func.layout.is_cold(b))] += 1;
                    stats[2] += usize::from(op == Opcode::Brif);
                    stats[3] += usize::from(op.is_call());
                }
            }
        }""")
code = code[:start] + r"""
    fn script(&mut self, isa: &OwnedTargetIsa, job: &MachineJob) -> Option<(Vec<u8>, Box<[u32]>)> {
        static ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let selected: usize = std::env::var("J8_CASE").unwrap().parse().unwrap();
        let trusts = std::env::var("J8_OPT").unwrap();
        let mut all = Vec::new();
        for mode in 0..3 {
            script::MODE.set(mode);
            let mut stats = [0; 4];
            let result = self.trial(isa, job, Some(&mut stats));
            let (bytes, entries) = result.as_ref().map_or((0, 0), |(c,e)| (c.len(),e.len()));
            let [hot,cold,branches,calls] = stats;
            println!("code,{trusts},{selected},{id},{mode},{},{entries},{hot},{cold},{branches},{calls},{bytes}", job.source.code.insns.len());
            all.push(result);
        }
        if selected == 0 {
            for order in [[0,1,2], [2,1,0], [1,2,0], [0,2,1], [2,0,1], [1,0,2]] {
                for mode in order {
                    script::MODE.set(mode);
                    let start = Instant::now();
                    let result = self.trial(isa, job, None);
                    let ns = start.elapsed().as_nanos();
                    assert!(result == all[mode]);
                    println!("time,{trusts},{selected},{id},{mode},{ns}");
                }
            }
        }
        all.swap_remove(selected)
    }

""" + trial + code[stop:]
lib.write_text(code, encoding="utf8")

tool = Path("tools/bench_codegen.rs")
driver = tool.read_text(encoding="utf8")
anchor = "    for (script, expected) in ["
assert driver.count(anchor) == 1
driver = driver.replace(anchor, anchor + """
        (include_str!("../tests/j8-secondary-lookup.js"), "secondary ok"),
        (include_str!("../tests/j8-header-paths.js"), "paths ok"),
        (include_str!("../tests/j8-builtin-queries.js"), "queries ok"),
        (include_str!("../tests/j8-paired-calls.js"), "12288,8192,8192,4096"),
""")
assert driver.count("    for (script, expected) in [") == 1
anchor = "\n}\n\nfn main()"
assert driver.count(anchor) == 1
driver = driver.replace(anchor, r"""
    let (calls, hits) = j8::executor::Helpers::probe_counts();
    let selected = std::env::var("J8_CASE").unwrap();
    let opt = std::env::var("J8_OPT").unwrap();
    println!("counts,{opt},{selected},{calls},{hits}");
    if selected == "0" {
        assert_eq!((calls, hits), (0, 0));
    } else if opt == "0" {
        assert!(calls > 0 && hits > 0 && hits <= calls);
    }
""" + anchor)
tool.write_text(driver, encoding="utf8")
with Path("js/Cargo.toml").open("a", encoding="utf8") as manifest:
    manifest.write('\n[[bin]]\nname = "lookup-check"\npath = "../tools/bench_codegen.rs"\n')
target = Path("lookup-target").resolve()
subprocess.run(["cargo","build","--manifest-path","js/Cargo.toml","--target-dir",str(target),"--release",
                "-p","j8","-p","j8framework","--bin","lookup-check","--features",
                "j8/cranelift,j8framework/whole,hashbrown/default-hasher"], check=True)
with open("lookups.csv","w",encoding="utf8") as f:
    for trusts in ["0","1"]:
        for mode in range(3):
            env = dict(os.environ, J8_CASE=str(mode), J8_OPT=trusts)
            subprocess.run([str(target/"release/lookup-check.exe")], stdout=f, env=env, timeout=400, check=True)
            print(f"Ten cases passed with J8_OPT={trusts}, executing mode {mode}")
rows = [s for s in Path("lookups.csv").read_text().splitlines() if s.startswith("code,")]
assert len(rows) >= 18 and len(rows) % 3 == 0
print(len(rows)//3, "jobs compared")
