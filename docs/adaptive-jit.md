# Adaptive JavaScript compilation

The interpreter counts calls and loop back edges. During startup it usually defers compilation for up to eight extra rounds so that short functions finish without competing with the compiler. In the default browser configuration each round costs 400 calls or back edges.

At an existing decision point, a function of up to 256 bytecode instructions can skip the remaining deferrals after two rounds if one of its first eight loops has taken at least 800 back edges. The engine still collects call feedback, uses the same background compiler and checks types in generated code. The interpreter fallback, debugger, persistent script policy and WebAssembly compiler stay in place. The limits bound the work per decision and are tuning choices.

A function with a call site, at most 32 instructions and at most one loop can start collecting call feedback at the first hot interval. A loop with no calls keeps the normal back-edge test. The integer batching rule below still runs first.

A small caller with one or two call sites can include observed JavaScript functions in its first compilation. At least one site must have a single function target. An unvisited site does not block the other one. The existing inliner guards each target. If the caller has a loop, the inliner can also include its callees’ immediate targets when the usual safety checks permit.

A loop-free wrapper can wait up to 4 deferrals before requesting its own code, giving its caller time to collect targets. When a compiler job requests a small loop-free helper as an inline candidate, that helper can wait for up to 16 deferrals in total before requesting a separate compilation. Another caller cannot restart its count. An independent function without loops or calls keeps its previous one-deferral policy. Disabling adaptive compilation disables these shortcuts.

Repeated JSON objects can share an immutable property layout. Each realm keeps one such layout for records of at most 16 fields with at most 64 bytes per name. A match requires every decoded property name in the same order. Each parse creates a fresh object with the values it just read. Duplicate names go through normal property definition. For small inputs without a local string table, the parser looks up short unescaped ASCII values in the existing realm cache, which compares all bytes on a hit.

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

Use `--page reports` to run the same 6,000 calls to the report validator and aggregator in a fresh page. Compare its `metrics` time with the same entry in `suite` to check for effects of the earlier scripts. Keep the two results separate.

The browser measures `load_ms` from the navigation request until the load completes. The `ms` entries time work inside a script, excluding its initial parse. Avoid running builds alongside measurements. Keep raw samples so that background load and differences between paired runs remain visible.

## Locate layout costs

Run the same grid with timing marks around the existing height reads.

~~~sh
python tools/bench_engine.py target/preview11 target/release/sanderling --page layout --rounds 10 --output target/layout.jsonl
~~~

`first_layout` covers the first synchronous read of `grid.offsetHeight`. `redraw_layout` covers the read after sorting and replacing all the cards. Both include any pending style work. The five reads after class changes are combined in `restyle`. Use the unmarked `app` page for navigation comparisons.

The layout pool keeps three participants on machines with fewer than eight logical CPUs. Larger machines use half the available parallelism up to six participants. A large grid can reuse an intrinsic height once when the only change in a vertical size request is the switch from minimum to maximum available content height. The vertical measurement code ignores that input. The grid keeps up to 32 entries during one layout pass. A subsequent layout or a change in any other input requires a fresh measurement.

## Interpret the JS score

The default suite reports a speed ratio relative to the first build. For each of dashboard, fields, calls, burst, metrics and warm, divide the baseline median time by the candidate median time. Take the geometric mean of the six ratios. A score of 1.30 means 30% higher speed. The grid, correctness checks and navigation times are separate. Check individual results, especially the short integer loops in burst, which can move the score substantially.

On builds with threaded dispatch, numeric increment-and-compare instructions can take a back edge directly. Before compilation, a straight-line loop of up to twelve operations may combine iterations if its only inputs are an integer counter and accumulator, and the result is coerced to a signed 32-bit integer. The interpreter charges the skipped instructions and back edges, stops before the next budget or tier check and runs the final iteration normally. Other loops keep using the existing handlers.

When integer batches handle at least half an interval in a function with just one loop, the adaptive policy can defer a new compilation until the next interval. This leaves workers available for other scripts. The delay ends when that loop reaches 64 times the compilation threshold. Cached code, pending jobs and the final call feedback window follow their existing paths.
