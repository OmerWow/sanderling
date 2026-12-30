# Small helper calls in hot loops

The baseline is [Preview 20](https://github.com/sanderlingbrowser/sanderling/tree/76fd4652ccf809b1a493f36cef3f4fadc21b1669). It already includes many changes from the earlier version of PR #9, including integer batching and the grid layout changes. The measurements here supersede the earlier results for that PR.

## What changed

During startup J8 can defer compilation to save worker time. At a hot threshold, a function with one busy loop and at most 48 bytecode instructions can start recording call targets during that wait. At least one call must have kept a single JavaScript target for half an observation interval. A call that has seen several targets rules the loop out.

An eligible wrapper can record its own calls for one interval. For a first, page-local compilation, J8 can then inline a wrapper and its immediate helpers. Each helper can contribute at most 32 instructions and the whole job has a budget of 64 extra instructions. The existing checks on call targets and the interpreter fallback still apply. No extra checks run on each interpreter dispatch. The [regression test](../tests/j8-loop-helpers.js) changes targets after warmup and in the middle of a loop.

The other change selects a [combined compiler profile](../packaging/profile/README.md) for x64 MSVC builds on Windows. Other targets keep the original record. The extra file is a build input. It adds no runtime dependency.

## Measurements on Windows x64

The [direct comparison](https://github.com/sanderlingbrowser/sanderling/actions/runs/52650492949) ran on one GitHub-hosted Windows Server 2022 VM with four logical processors, an AMD EPYC 7763 and Mesa software rendering. Previous PR means [e5b858e](https://github.com/sanderlingbrowser/sanderling/commit/e5b858e531eacdebbbcdaa0f8498678c46701aad), based on Preview 16. The [candidate binary](https://github.com/sanderlingbrowser/sanderling/commit/6429d44a7e5bc1bb98eea83dbba0522257b9944f) used the engine, lockfile and profile inputs in this change.

| Measurement | Preview 11 | Preview 14 | Previous PR | Preview 20 | Candidate |
| --- | ---: | ---: | ---: | ---: | ---: |
| Speedometer 3.1 | — | 4.712 | 4.607 | 4.698 | 4.994 |
| Card grid load, ms | 493.25 | 495.12 | 498.24 | 480.71 | 463.38 |
| First forced layout, ms | 114.32 | 109.08 | 120.64 | 111.70 | 103.20 |
| Layout after redraw, ms | 47.94 | 49.75 | 49.55 | 50.18 | 40.25 |
| Pricing load, ms | 502.16 | 496.33 | 239.39 | 496.36 | 225.51 |
| Cold pricing call, ms | 8.295 | 8.235 | 8.155 | 8.270 | 7.700 |
| Eight warmed calls, ms | 58.785 | 58.790 | 48.420 | 57.180 | 46.285 |
| Report load, ms | 197.366 | 189.879 | 124.687 | 125.654 | 119.758 |
| Aggregation, ms | 49.560 | 52.790 | 40.450 | 41.820 | 38.805 |

The table gives medians. Percent changes use the geometric mean of ratios within each round, so they can differ from ratios of the medians. Higher scores and lower times are better.

* The score rose 6.02% against Preview 14, 6.75% against Preview 20 and 8.88% against the previous PR. The candidate won all four rounds against each. Four rounds give limited precision.
* Warmed calls took 3.91% less time than the previous PR, winning 31 of 40 rounds. The approximate 95% interval for time was −6.89% to −0.84%. Aggregation took 5.59% less time, with a wider interval of −11.37% to +0.57%. Both intervals use a t interval on the mean log ratios of reversed pairs.
* The geometric mean of seven median navigation times fell 26.93% against Preview 11, 13.51% against the previous PR and 21.56% against Preview 20. These are local fixtures. Five share article or grid content with the profile training pages. Training excluded pricing, reports and Speedometer. Pricing loads clustered in two bands, and the size of the navigation gains varied across machines.

The [profile-only comparison](https://github.com/sanderlingbrowser/sanderling/actions/runs/52641538965) gained 6.47% in Speedometer against stock Preview 20. In the [separate inlining experiment](https://github.com/sanderlingbrowser/sanderling/actions/runs/52642171861), the profile alone took 12.32% longer than the previous PR on warmed calls. Bounded inlining cut that time by 11.99%, with a −0.03% change in the score against the profile alone. Scheduling calls earlier without the inlining budget hurt pricing performance.

## Replication on four Windows VMs

The same candidate beat the same Preview 14 executable in all 16 paired rounds. The geometric mean gain was 5.96%. Each row compares four complete Speedometer 3.1 sessions per build on one VM. The score columns show medians. Differences between hosts make absolute scores across rows unsuitable for comparing code changes.

| Run | CPU | Preview 14 | Candidate | Paired gain |
| --- | --- | ---: | ---: | ---: |
| [Inlining](https://github.com/sanderlingbrowser/sanderling/actions/runs/52642171861) | Xeon 8573C | 4.946 | 5.206 | 4.80% |
| [Direct comparison](https://github.com/sanderlingbrowser/sanderling/actions/runs/52650492949) | EPYC 7763 | 4.712 | 4.994 | 6.02% |
| [Code cache](https://github.com/sanderlingbrowser/sanderling/actions/runs/52651302914) | EPYC 9V74 | 6.191 | 6.543 | 5.83% |
| [Compiler](https://github.com/sanderlingbrowser/sanderling/actions/runs/52658175095) | Xeon 8573C | 5.069 | 5.412 | 7.19% |

The candidate took 2.30% less time on warmed pricing calls than the previous PR, winning 76 of 100 pairs. All four VM estimates favored the candidate, by 1.14% to 3.91%. Report aggregation took 4.34% less time, winning 36 of 56 pairs. These estimates weight each VM equally after taking the geometric mean of its paired time ratios.

The last two runs also tested changes on top of the candidate. Entering cached code on the first call scored 1.66% lower, or 0.34% lower with reusable inlined helpers. Reusing Cranelift workspaces scored 1.01% lower, or 0.19% lower with single-pass register allocation for eligible functions. Each four-pair interval included zero. These variants remain on the benchmark branch.

## Reproduction

Use the [comparison workflow](https://github.com/sanderlingbrowser/sanderling/blob/fdca7abec1260a4b1c5d538a4440a1d0a0391dee/.github/workflows/speedometer-windows.yml) for build identifiers, binary hashes, software graphics and ordering. The browser builds used the preview profile. The [Speedometer driver](../tools/bench_speedometer.py) runs [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) in a visible 850 × 650 CSS pixel window at scale 1 with a fresh profile. Each build runs once in each position. Each of the 16 sessions includes all 10 iterations, 20 suites and 580 actions.

For page measurements, use distinct executable names and a new output file for each page. For example, on Windows, from the repository root, with both build directories on hand, run

    python tools/bench_engine.py before/stock.exe after/candidate.exe --page pricing --rounds 40 --output pricing.jsonl

The harness uses loopback HTTP and a fresh process for each navigation. Orders are shuffled and then reversed. Pricing measures one cold call, runs twelve warmups and times eight calls together. Use 20 rounds for `reports` and eight each for `app`, `layout`, `components`, `article` and `suite`. All 500 navigation results matched their expected values.

The [agent checks](https://github.com/sanderlingbrowser/sanderling/actions/runs/52654851160) ran seven tests against the same candidate executable. The [loop comparison](https://github.com/sanderlingbrowser/sanderling/actions/runs/52642171861) also checked repeated visits, DOM state, 39 geometry and computed-style records and JPEG captures. Equal JPEGs cannot establish pixel equality. The timings cover Windows only.
