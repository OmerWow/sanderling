"""Compare three allocator implementations in one disposable compiler build."""
from pathlib import Path
import statistics
import os
import subprocess

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
    raise SystemExit("Use the GitHub-hosted diagnostic job.")

ion = Path("js/vendor/regalloc2/src/ion")
policies = (
    "e54100b2175bcb4cf85c1b4308e0bf8d2556f660",
    "ad575bafb6fe986afe034abd9b9caab8a8c6445d",
    "901d7458ae6b27bf26dd3aa2d38c8de8eeb54fb0",
)


def change(name, pairs):
    path = ion/name
    text = path.read_text()
    for a, b in pairs:
        assert text.count(a) == 1, a
        text = text.replace(a, b)
    path.write_text(text)


# Compile the three versions as ordinary methods. All runs use the same
# instructions from Cranelift, on the same worker and with the same hints.
path = ion/"process.rs"
start = "    pub fn try_to_allocate_bundle_to_reg"
end = "    pub fn evict_bundle"
bodies = []
sources = []
for i, rev in enumerate(policies):
    text = subprocess.check_output(["git", "show", rev+":"+str(path)], text=True)
    body = text[text.index(start):text.index(end)]
    sources.append(body)
    bodies.append("    #[inline(never)]\n" + body.replace(start, "    fn trial_"+str(i)))
dispatch = body.split('        trace!')[0] + """
        match self.ctx.which {
            0 => self.trial_0(bundle, reg, max_allowable_cost, conflicts),
            1 => self.trial_1(bundle, reg, max_allowable_cost, conflicts),
            _ => self.trial_2(bundle, reg, max_allowable_cost, conflicts),
        }
    }

"""
current = path.read_text()
base = current[current.index(start):current.index(end)]
assert base in sources
change("process.rs", [(base, dispatch+"".join(bodies))])
change("data_structures.rs", [
    ("pub struct Ctx {", "pub struct Ctx {\n    pub(crate) which: usize,\n    pub(crate) ns: u128,"),
    ("            pregs: Default::default(),", "            which: 0, ns: 0,\n            pregs: Default::default(),"),
])
change("mod.rs", [
    ("        self.process_bundles()?;", """        let start = std::time::Instant::now();
        self.process_bundles()?;
        self.ctx.ns = start.elapsed().as_nanos();"""),
    ("pub fn run<F: Function>(", """extern crate std;

fn move_fields((point, crate::Edit::Move {from, to}): &(crate::ProgPoint, crate::Edit))
    -> (crate::ProgPoint, crate::Allocation, crate::Allocation)
{
    (*point, *from, *to)
}

pub fn run<F: Function>(
    func: &F,
    mach_env: &MachineEnv,
    ctx: &mut Ctx,
    annotations: bool,
    validate: bool,
) -> Result<(), RegAllocError> {
    let mut a = [Ctx::default(), Ctx::default(), Ctx::default()];
    for (i, state) in a.iter_mut().enumerate() {
        state.which = i;
    }
    let mut rows = [[0u128; 6]; 6];
    for (row, order) in rows.iter_mut().zip([[0,1,2],[2,1,0],[1,2,0],[0,2,1],[2,0,1],[1,0,2]]) {
        for i in order {
            let start = std::time::Instant::now();
            run_once(func, mach_env, &mut a[i], annotations, validate)?;
            row[i+3] = start.elapsed().as_nanos();
            row[i] = a[i].ns;
        }
        let x = &a[0].output;
        for other in &a[1..] {
            let y = &other.output;
            if !(x.edits.iter().map(move_fields).eq(y.edits.iter().map(move_fields))
                && x.allocs == y.allocs
                && x.num_spillslots == y.num_spillslots
                && x.inst_alloc_offsets == y.inst_alloc_offsets
                && x.debug_locations == y.debug_locations) {
                std::eprintln!("Allocation mismatch for {} instructions", func.num_insts());
                std::process::abort();
            }
        }
    }
    for (n, t) in rows.iter().enumerate() {
        std::println!("alloc,{},{},{},{},{},{},{},{}", func.num_insts(), n, t[0],t[1],t[2],t[3],t[4],t[5]);
    }
    run_once(func, mach_env, ctx, annotations, validate)
}

fn run_once<F: Function>("""),
])

with Path("js/Cargo.toml").open("a") as manifest:
    manifest.write('\n[[bin]]\nname = "compiler-check"\npath = "../tools/bench_codegen.rs"\n')

target = Path("audit-target").resolve()
subprocess.run(["cargo","build","--manifest-path","js/Cargo.toml","--target-dir",str(target),
                "--release","-p","j8","-p","j8framework","--bin","compiler-check",
                "--features","j8/cranelift,j8framework/whole,hashbrown/default-hasher"],check=True)
with Path("registers.csv").open("w") as output:
    result = subprocess.run([str(target/"release/compiler-check")], stdout=output, check=True, stderr=subprocess.PIPE)
assert b"panicked at" not in result.stderr, result.stderr[:500]
rows = [list(map(int, row.split(",")[1:])) for row in Path("registers.csv").read_text().splitlines()
        if row.startswith("alloc,")]
assert len(rows) >= 60 and all(sum(r[1] == i for r in rows)*6 == len(rows) for i in range(6))
print(len(rows)//6, "matched compiler inputs in all six orders")
for label, i in (("Process bundles",2), ("Complete allocation",5)):
    totals = [sum(r[i+j] for r in rows) for j in range(3)]
    print(label, "summed ms", [round(s/1e6, 3) for s in totals])
    for j in [1, 2]:
        print("trial", j, f"{totals[j]/totals[0]-1:+.2%}",
              "median paired time", f"{statistics.median(r[i+j]/r[i] for r in rows if r[i])-1:+.2%}")
