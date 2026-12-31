# Host call frames and WebIDL wrappers on Linux against Preview 25

**Keep the scheduling build.** It won all eight rounds against the release. Shorter call frames changed its score by −0.13% (−0.97% to +0.72%). Specializing WebIDL dispatch reduced the score in every round, averaging −0.89% (−1.41% to −0.37%). Neither change improved the page timings with a clear margin.

## Why specialize host calls

The [unscored diagnostic](https://github.com/sanderlingbrowser/sanderling/actions/runs/52908603630) counted 7,016,448 completed calls from JavaScript into the browser. Of 6,979,581 ordinary calls, 6,615,560 (94.8%) had at most two arguments. Constructors accounted for another 36,867 calls.

| Arguments | Ordinary calls |
| --- | ---: |
| 0 | 4,246,314 |
| 1 | 1,496,643 |
| 2 | 872,603 |
| 3 | 53,541 |
| 4 | 4,370 |
| 5 or more | 306,110 |

The diagnostic saved 1,713 batches of 4,096 completed calls. It omitted each thread’s final incomplete batch. Among 54,487 sampled calls, mean setup took 107 ns and return handling took 47 ns, including timer overhead. Time inside the native function averaged 4,438 ns and can include nested calls. Those numbers include page preparation. They cannot be added to estimate time saved on Speedometer.

The experiments draw on [V8’s fast API call design](https://chromium.googlesource.com/v8/v8/+/refs/heads/main/include/v8-fast-api-calls.h) and [JavaScriptCore’s DOM signatures](https://github.com/WebKit/WebKit/blob/main/Source/JavaScriptCore/domjit/DOMJITSignature.h). Each starts from [the same J8 scheduling build](https://github.com/sanderlingbrowser/sanderling/tree/1eb38e59ca34a7b86825eaf6f80773492eac2180). The implementations use only existing Sanderling code and Rust types.

- [Short frames](https://github.com/sanderlingbrowser/sanderling/tree/92e9156f64509da9b90031d85a182f17fde73bd7/js/servo/mozjs/src/engine/function.rs) gives zero-, one- and two-argument calls just the live slots for the callee, receiver and arguments. Larger calls and constructors take the original path. Every frame is registered with the collector before the native call.
- [DOM wrappers](https://github.com/sanderlingbrowser/sanderling/tree/0a1213837dfb22461cf10a85dc2d97383d0a75cc/engine/servo-script-bindings/utils.rs) asks Rust to inline the generic WebIDL dispatcher into each wrapper. The compiler sees a fixed policy and callback at each site. All receiver, realm and origin checks remain in the shared source.

The [two builds](https://github.com/sanderlingbrowser/sanderling/actions/runs/52911000996) passed 41 enabled Rust tests each, with two ignored per build. All four browsers passed the [additional cases](https://github.com/sanderlingbrowser/sanderling/blob/00235da5c5eee5a1c0a8bcfe9a54b54185807b31/tests/j8-host-frames.js) for argument conversion during nested calls, an exception during conversion, invalid receivers, constructors and calls up to seven arguments.

A [follow-up on the same executables](https://github.com/sanderlingbrowser/sanderling/actions/runs/52918820371) checked missing arguments and extracted setters. All four passed.

## Scores

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52913706467) compared each build directly with the [published Preview 25 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.25). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 1280 × 900 CSS pixel window with Mesa software graphics at scale 1.

All 32 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 18,560 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 25 | J · Depth and size | P · Short frames | F · DOM wrappers |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RJFP | 5.31993 | 5.46452 | 5.42969 | 5.39707 |
| 2 | JPRF | 5.41263 | 5.50175 | 5.39065 | 5.43934 |
| 3 | PFJR | 5.29374 | 5.43540 | 5.50133 | 5.40665 |
| 4 | FRPJ | 5.41542 | 5.43252 | 5.45174 | 5.42709 |
| 5 | RFJP | 5.40526 | 5.50491 | 5.45882 | 5.39874 |
| 6 | FPRJ | 5.37194 | 5.47402 | 5.50259 | 5.40199 |
| 7 | PJFR | 5.33543 | 5.43425 | 5.43740 | 5.40123 |
| 8 | JRPF | 5.35805 | 5.41498 | 5.43439 | 5.40188 |
| Median |  | 5.36499 | 5.44996 | 5.44457 | 5.40194 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| Depth and size vs Preview 25 | +1.75% | +1.09% to +2.41% | 8/8 | +0.53% | +1.98% |
| Short frames vs Preview 25 | +1.62% | +0.55% to +2.70% | 7/8 | +0.44% | +1.84% |
| DOM wrappers vs Preview 25 | +0.85% | +0.24% to +1.45% | 7/8 | -0.13% | +1.03% |
| Short frames vs Depth and size | -0.13% | -0.97% to +0.72% | 5/8 | -0.10% | -0.14% |
| DOM wrappers vs Depth and size | -0.89% | -1.41% to -0.37% | 0/8 | -0.65% | -0.93% |
| DOM wrappers vs Short frames | -0.76% | -1.47% to -0.05% | 1/8 | -0.56% | -0.80% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 25 | Depth and size | Short frames | DOM wrappers |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 259.532 | 249.154 | 250.070 | 248.203 |
| Cold pricing call | 9.800 | 9.700 | 9.185 | 9.340 |
| Warmed calls | 53.145 | 45.675 | 45.575 | 45.330 |
| Report load | 132.382 | 134.715 | 132.129 | 132.320 |
| Aggregation | 37.875 | 37.205 | 36.800 | 37.290 |

All 384 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| Depth and size vs Preview 25 | Pricing load | -3.90% | -5.34% to -2.45% | 48/60 |
| Depth and size vs Preview 25 | Cold pricing call | -0.30% | -5.42% to +5.09% | 29/60 |
| Depth and size vs Preview 25 | Warmed calls | -17.84% | -22.24% to -13.19% | 56/60 |
| Depth and size vs Preview 25 | Report load | +0.72% | -2.05% to +3.55% | 17/36 |
| Depth and size vs Preview 25 | Aggregation | -0.86% | -6.52% to +5.15% | 19/36 |
| Short frames vs Preview 25 | Pricing load | -3.83% | -5.56% to -2.06% | 48/60 |
| Short frames vs Preview 25 | Cold pricing call | -3.20% | -8.89% to +2.85% | 28/60 |
| Short frames vs Preview 25 | Warmed calls | -16.70% | -19.25% to -14.08% | 56/60 |
| Short frames vs Preview 25 | Report load | -0.41% | -3.09% to +2.34% | 17/36 |
| Short frames vs Preview 25 | Aggregation | -4.49% | -8.32% to -0.51% | 23/36 |
| DOM wrappers vs Preview 25 | Pricing load | -4.37% | -6.33% to -2.37% | 49/60 |
| DOM wrappers vs Preview 25 | Cold pricing call | -2.36% | -6.72% to +2.21% | 31/60 |
| DOM wrappers vs Preview 25 | Warmed calls | -19.18% | -22.45% to -15.79% | 56/60 |
| DOM wrappers vs Preview 25 | Report load | -0.23% | -2.75% to +2.36% | 19/36 |
| DOM wrappers vs Preview 25 | Aggregation | -1.19% | -5.15% to +2.93% | 18/36 |
| Short frames vs Depth and size | Pricing load | +0.08% | -1.71% to +1.90% | 30/60 |
| Short frames vs Depth and size | Cold pricing call | -2.90% | -9.40% to +4.06% | 34/60 |
| Short frames vs Depth and size | Warmed calls | +1.38% | -3.73% to +6.77% | 31/60 |
| Short frames vs Depth and size | Report load | -1.12% | -4.17% to +2.04% | 20/36 |
| Short frames vs Depth and size | Aggregation | -3.67% | -7.90% to +0.76% | 18/36 |
| DOM wrappers vs Depth and size | Pricing load | -0.48% | -2.54% to +1.62% | 30/60 |
| DOM wrappers vs Depth and size | Cold pricing call | -2.06% | -7.24% to +3.41% | 28/60 |
| DOM wrappers vs Depth and size | Warmed calls | -1.64% | -6.03% to +2.95% | 33/60 |
| DOM wrappers vs Depth and size | Report load | -0.94% | -4.04% to +2.26% | 21/36 |
| DOM wrappers vs Depth and size | Aggregation | -0.34% | -5.40% to +4.99% | 18/36 |
| DOM wrappers vs Short frames | Pricing load | -0.56% | -2.30% to +1.22% | 29/60 |
| DOM wrappers vs Short frames | Cold pricing call | +0.87% | -4.91% to +7.00% | 33/60 |
| DOM wrappers vs Short frames | Warmed calls | -2.98% | -6.63% to +0.81% | 36/60 |
| DOM wrappers vs Short frames | Report load | +0.18% | -2.35% to +2.78% | 15/36 |
| DOM wrappers vs Short frames | Aggregation | +3.46% | +0.06% to +6.97% | 16/36 |

## Suite medians in milliseconds

| Suite | Preview 25 | Depth and size | Short frames | DOM wrappers |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 198.660 | 194.915 | 193.485 | 202.655 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 177.290 | 179.705 | 180.375 | 178.380 |
| TodoMVC-WebComponents | 71.085 | 71.990 | 71.695 | 72.405 |
| TodoMVC-React-Complex-DOM | 228.245 | 206.420 | 201.610 | 207.690 |
| TodoMVC-React-Redux | 251.235 | 229.680 | 228.550 | 230.535 |
| TodoMVC-Backbone | 143.330 | 144.450 | 142.450 | 143.935 |
| TodoMVC-Angular-Complex-DOM | 231.300 | 228.450 | 226.340 | 233.605 |
| TodoMVC-Vue | 128.090 | 129.475 | 128.375 | 129.105 |
| TodoMVC-jQuery | 645.565 | 651.450 | 645.295 | 657.390 |
| TodoMVC-Preact-Complex-DOM | 65.390 | 64.450 | 65.750 | 67.235 |
| TodoMVC-Svelte-Complex-DOM | 51.085 | 51.470 | 52.545 | 52.520 |
| TodoMVC-Lit-Complex-DOM | 78.390 | 80.080 | 78.925 | 80.635 |
| NewsSite-Next | 319.660 | 320.505 | 323.230 | 319.200 |
| NewsSite-Nuxt | 293.670 | 281.645 | 286.635 | 281.970 |
| Editor-CodeMirror | 87.000 | 77.240 | 74.750 | 80.995 |
| Editor-TipTap | 248.965 | 247.605 | 246.085 | 254.315 |
| Charts-observable-plot | 234.820 | 232.455 | 235.635 | 231.230 |
| Charts-chartjs | 228.255 | 228.505 | 230.085 | 230.835 |
| React-Stockcharts-SVG | 461.460 | 419.840 | 429.650 | 442.650 |
| Perf-Dashboard | 221.570 | 219.585 | 225.615 | 223.180 |

## Input checks

All four builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The Linux captures use JPEG and may conceal small pixel differences.

[Session CSV](linux-host25.csv) · [Page timings](linux-host25-pages.csv)

- Preview 25 used SHA-256 `2d64689924ac3515ffa772636fa3f5c1041e682397dc2bf839565459b049cf79`.
- Depth and size used SHA-256 `127f18ca57c7c64d22a6b8e5bfa1492462fd96fde6e67f22fabd758589e7a62b`.
- Short frames used SHA-256 `84a73e00dcc9c0d7325328d045d587df3de9e907656ff4ebfb891dc0dbfa6efe`.
- DOM wrappers used SHA-256 `19883013969602e4416fd796a61d77e5d9fe02024b14c6f31d067cc22897b43d`.
