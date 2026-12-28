# Adaptive JavaScript compilation

The interpreter counts calls and loop back edges. During startup it usually defers compilation for up to eight extra rounds so that short functions finish without competing with the compiler. In the default browser configuration each round costs 400 calls or back edges.

At an existing decision point, a function of up to 256 bytecode instructions can skip the remaining deferrals after two rounds if one of its first eight loops has taken at least 800 back edges. The engine still collects call feedback, uses the same background compiler and checks types in generated code. The interpreter fallback, debugger, persistent script policy and WebAssembly compiler stay in place. The limits bound the work per decision and are tuning choices.

## Compare two builds

Build both revisions with the same toolchain and options. From a clean preview 11 checkout, run the following commands and save the executable before switching revisions. On Windows the executable has an .exe suffix.

~~~sh
cargo build --release --locked --bin sanderling
cp target/release/sanderling target/preview11
~~~

After switching to the candidate, run the following commands. The Python script uses only the standard library. Output paths must be new files.

~~~sh
cargo build --release --locked --bin sanderling
python tools/bench_jit.py target/preview11 target/release/sanderling --pairs 10 --output target/results.jsonl
python tools/bench_jit.py target/release/sanderling target/release/sanderling --legacy-before --pairs 4 --cases numbers properties typed --output target/control.jsonl
~~~

Every sample loads a local page in a fresh browser process. The order of the builds reverses each pair. The script reports median milliseconds inside the page and records load time and private memory separately. A negative percentage means less time. The app case times the repository's card grid including DOM work and layout. The warm case runs the same function once before timing. The other kernels use independent functions to measure the transition from interpretation to compiled code. The semantics check runs once per build. A mismatch in any case stops the run.

## Diagnose a run

Set J8_ADAPTIVE_JIT=0 to restore the previous scheduling rule. Set J8_TRACE_JIT=1 to write tier events to stderr. Each line records an event, the bytecode instruction count and the number of deferrals. A request is a job accepted by the compiler. An install means the executor picked up code, including cache hits. A promotion skips startup deferrals and still needs feedback before compilation. Trace output can affect scheduling, so the benchmark disables it unless explicitly requested.

~~~sh
python tools/bench_jit.py target/release/sanderling target/release/sanderling --legacy-before --trace --pairs 1 --cases numbers short --output target/diagnostic.jsonl
~~~

## Measure page loads

Use `tools/bench_engine.py` to compare complete browser navigations with in-page timings. Pass the preview 11 binary first. Additional binaries can be intermediate commits. Each round shuffles the builds or reverses the previous round's order. All runs start a fresh browser, fetch the page over loopback and check the results before recording a sample.

~~~sh
python tools/bench_engine.py target/preview11 target/release/sanderling --page app --rounds 12 --output target/grid.jsonl
python tools/bench_engine.py target/preview11 target/release/sanderling --page pricing --rounds 12 --output target/pricing.jsonl
~~~

The default `suite` measures the card grid followed by several scripts on the same page. Choose `app` or `article` for a standalone repository page. The `components` variant registers 96 custom elements and uses them as the cards. The `pricing` page times one invocation before any warm-up, then eight invocations after twelve warm-ups. Its navigation includes all 21 invocations.

The browser measures `load_ms` from the navigation request until the load completes. The `ms` entries time work inside a script, excluding its initial parse. Avoid running builds alongside measurements. Keep raw samples so that background load and differences between paired runs remain visible.
