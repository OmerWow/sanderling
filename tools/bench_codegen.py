"""Compare the same MachineJob under six orders, outside timed browser runs."""
import os
from pathlib import Path
import subprocess
import sys

if os.environ.get('RUNNER_ENVIRONMENT') != 'github-hosted' or sys.platform != 'win32':
    sys.exit("Use the hosted Windows diagnostics job.")

src = Path("js/crates/j8cranelift/src/lib.rs")
text = src.read_text(encoding="utf8")
# Use a persistent frontend and private storage for each policy. The
# independent reference drops its context after each compilation.
for old, new in [
    ("c.script(isa, &job)", "c.compare(isa, &job)"),
    ("job: &MachineJob) -> Option<(Vec<u8>, Box<[u32]>)>", "job: &MachineJob, mode: usize) -> Option<(Vec<u8>, Box<[u32]>)>"),
    ("if bytes.len() <= Batch::FULL", "if mode != 0 && bytes.len() <= Batch::FULL"),
    ("let target = if first { with_allocator(true, true).unwrap_or(isa)", "let target = if first && mode == 2 { with_allocator(true, true).expect(\"single pass\")"),
]:
    assert text.count(old) == 1, old
    text = text.replace(old, new)

text += r"""
impl Compiler {
    fn compare(&mut self, isa: &OwnedTargetIsa, job: &MachineJob) -> Option<(Vec<u8>, Box<[u32]>)> {
        thread_local! {
            static COMPILERS: std::cell::RefCell<[Compiler; 3]> = std::cell::RefCell::new(Default::default());
        }
        COMPILERS.with(|all| {
            let mut compilers = all.borrow_mut();
            let mut result = None;
            for order in [[0,1,2],[2,1,0],[1,2,0],[0,2,1],[2,0,1],[1,0,2]] {
                let mut times = [0; 3];
                let mut runs = [None, None, None];
                for i in order {
                    let now = Instant::now();
                    runs[i] = compilers[i].script(isa, job, i);
                    times[i] = now.elapsed().as_nanos();
                }
                assert!(runs[0] == runs[1], "clearing a context changed emitted code or entries");
                let [Some((normal, entries)), _, Some((fast, other))] = &runs else {
                    assert!(runs.iter().all(Option::is_none));
                    println!("rejected");
                    return None;
                };
                assert_eq!(entries, other);
                println!("compile,{},{},{},{},{},{},{}", job.source.code.insns.len(), normal.len(), fast.len(),
                         u8::from(normal != fast), times[0], times[1], times[2]);
                result = runs[2].take();
            }
            result
        })
    }
}
"""
src.write_text(text,encoding="utf8")
target=Path("audit-target")
# Let Cargo link the diagnostic as an ordinary binary, with the same
# features as the library, without compiling workspace dev-dependencies.
with Path("js/Cargo.toml").open("a",encoding="utf8") as manifest:
    manifest.write('\n[[bin]]\nname = "compiler-check"\npath = "../tools/bench_codegen.rs"\n')
subprocess.run(["cargo","build","--manifest-path","js/Cargo.toml","--target-dir",str(target.resolve()),"--release",
                "-p","j8","-p","j8framework","--bin","compiler-check","--features","j8/cranelift,j8framework/whole,hashbrown/default-hasher"],check=True)
with open("codegen.csv","w",encoding="utf8") as f:
    subprocess.run([str((target/"release/compiler-check.exe").resolve())],stdout=f,check=True)
rows=[s for s in Path("codegen.csv").read_text().splitlines() if s.startswith("compile,")]
assert len(rows) >= 6 and len(rows) % 6 == 0
print(len(rows)//6,"jobs checked")
