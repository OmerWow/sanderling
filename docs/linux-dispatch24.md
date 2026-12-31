# Property reads and closure calls on Linux against Preview 24

The [earlier scheduling build](https://github.com/sanderlingbrowser/sanderling/tree/c249297b8d637d314845118122cd288f456b7b40) scored 5.257. A change to property reads scored 5.258 and a change to closure calls scored 5.269. Neither made a clear difference against that build. I [restored the earlier code](https://github.com/sanderlingbrowser/sanderling/commit/f1191dde3a68bcbeb841ec82b5cc65cf254ea36b) after the comparison.

[Guarded reads](https://github.com/sanderlingbrowser/sanderling/tree/05e5be89d901df6d827e68d207811bc4f97b5f10) checks previously seen receiver and prototype shapes before reading an inherited data slot or returning undefined for a missing property. Accessors still take the normal path. The idea of a series of guards followed by a result also appears in [SpiderMonkey’s CacheIR](https://source.firefox.dev/docs/js/cacheir.html). The change uses J8’s existing cache fields.

[Closure calls](https://github.com/sanderlingbrowser/sanderling/tree/c0177c8e51099ec236f7967b97ca0e56d118ac3e) starts from the same scheduling build, without the property change. The interpreter can count a local closure directly when recording it would leave the target list unchanged. New targets at sites with space still go through the usual recording logic.

The call build gained 1.55% against the release in eight wins. Against the scheduling build the estimated gain was 0.28% with a 95% interval from −1.27% to +1.85%. Cold pricing calls took an estimated 2.87% longer than the scheduling build, also inconclusive. The property build gained 1.23% against the release and lost 0.03% against the scheduling build. Neither change earned a spot in the PR.

## Diagnostic counts

A [separate run](https://github.com/sanderlingbrowser/sanderling/actions/runs/52884431363) instrumented the scheduling build and passed all 580 actions. It logged 2,968 complete batches of 32,768 events. Events overlap and the last incomplete batch on each thread is omitted. The diagnostic timings contributed no scores.

| Event | Count |
| --- | ---: |
| Direct and named interpreter call attempts | 15,327,208 |
| Local closures reached | 10,309,615 |
| Calls that required saving arguments | 291,194 |
| Previously recorded closure among several targets | 159,569 |
| Secondary property probe returned a value | 1,276,446 |
| Secondary property probe missed | 5,256,598 |
| Compiled calls that entered the generic call helper | 7,733,707 |
| Calls that continued to the general executor fallback | 1,617,146 |

These counts include page preparation. A property miss can still be served by another cache. The count gives an upper bound on opportunities among the recorded probes. Both [builds](https://github.com/sanderlingbrowser/sanderling/actions/runs/52887191396) passed 41 enabled Rust tests, with two ignored per build. [Browser cases](https://github.com/sanderlingbrowser/sanderling/blob/c962696bbd63ec0310733443064f318677c91924/tests/j8-secondary-lookup.js) exercise inherited reads across prototype changes, getters, throwing proxies, closure identity and calls with up to six targets.

## Scores

The VM used an AMD EPYC 7763. The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52889986779) compared each build directly with the [published Preview 24 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.24). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 1280 × 900 CSS pixel window with Mesa software graphics at scale 1.

All 32 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 18,560 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 24 | J · Depth and size | P · Guarded reads | F · Closure calls |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RJFP | 5.12525 | 5.18747 | 5.26502 | 5.25332 |
| 2 | JPRF | 5.22314 | 5.36675 | 5.30322 | 5.26338 |
| 3 | PFJR | 5.17092 | 5.24681 | 5.21153 | 5.27418 |
| 4 | FRPJ | 5.18305 | 5.28528 | 5.22543 | 5.29929 |
| 5 | RFJP | 5.20545 | 5.25008 | 5.25147 | 5.24922 |
| 6 | FPRJ | 5.24863 | 5.13773 | 5.26733 | 5.33124 |
| 7 | PJFR | 5.18884 | 5.30832 | 5.30878 | 5.19006 |
| 8 | JRPF | 5.17305 | 5.26437 | 5.19818 | 5.29971 |
| Median |  | 5.18594 | 5.25723 | 5.25824 | 5.26878 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| Depth and size vs Preview 24 | +1.27% | +0.01% to +2.54% | 7/8 | +0.70% | +1.37% |
| Guarded reads vs Preview 24 | +1.23% | +0.51% to +1.96% | 8/8 | +0.20% | +1.44% |
| Closure calls vs Preview 24 | +1.55% | +0.78% to +2.31% | 8/8 | +0.37% | +1.77% |
| Guarded reads vs Depth and size | -0.03% | -1.17% to +1.12% | 4/8 | -0.50% | +0.06% |
| Closure calls vs Depth and size | +0.28% | -1.27% to +1.85% | 5/8 | -0.33% | +0.39% |
| Closure calls vs Guarded reads | +0.31% | -0.85% to +1.48% | 4/8 | +0.17% | +0.33% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 24 | Depth and size | Guarded reads | Closure calls |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 264.462 | 256.604 | 255.996 | 258.129 |
| Cold pricing call | 9.610 | 9.365 | 9.455 | 9.660 |
| Warmed calls | 54.055 | 46.545 | 47.245 | 46.885 |
| Report load | 136.608 | 135.371 | 134.903 | 134.952 |
| Aggregation | 37.710 | 36.635 | 38.450 | 37.015 |

All 384 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| Depth and size vs Preview 24 | Pricing load | -3.72% | -6.08% to -1.31% | 44/60 |
| Depth and size vs Preview 24 | Cold pricing call | -2.25% | -7.55% to +3.36% | 31/60 |
| Depth and size vs Preview 24 | Warmed calls | -15.48% | -17.10% to -13.82% | 60/60 |
| Depth and size vs Preview 24 | Report load | -1.94% | -5.58% to +1.84% | 19/36 |
| Depth and size vs Preview 24 | Aggregation | -2.66% | -6.21% to +1.02% | 18/36 |
| Guarded reads vs Preview 24 | Pricing load | -3.76% | -5.73% to -1.74% | 45/60 |
| Guarded reads vs Preview 24 | Cold pricing call | -2.39% | -7.57% to +3.09% | 29/60 |
| Guarded reads vs Preview 24 | Warmed calls | -17.39% | -20.22% to -14.45% | 59/60 |
| Guarded reads vs Preview 24 | Report load | -0.94% | -4.46% to +2.70% | 23/36 |
| Guarded reads vs Preview 24 | Aggregation | +0.03% | -4.74% to +5.04% | 17/36 |
| Closure calls vs Preview 24 | Pricing load | -3.28% | -5.46% to -1.04% | 42/60 |
| Closure calls vs Preview 24 | Cold pricing call | +0.56% | -5.05% to +6.50% | 27/60 |
| Closure calls vs Preview 24 | Warmed calls | -15.64% | -17.36% to -13.88% | 59/60 |
| Closure calls vs Preview 24 | Report load | -1.41% | -4.44% to +1.72% | 20/36 |
| Closure calls vs Preview 24 | Aggregation | -2.03% | -5.88% to +1.98% | 22/36 |
| Guarded reads vs Depth and size | Pricing load | -0.03% | -1.85% to +1.82% | 30/60 |
| Guarded reads vs Depth and size | Cold pricing call | -0.14% | -6.24% to +6.36% | 30/60 |
| Guarded reads vs Depth and size | Warmed calls | -2.26% | -6.07% to +1.70% | 27/60 |
| Guarded reads vs Depth and size | Report load | +1.02% | -1.69% to +3.81% | 16/36 |
| Guarded reads vs Depth and size | Aggregation | +2.77% | -1.35% to +7.06% | 15/36 |
| Closure calls vs Depth and size | Pricing load | +0.47% | -0.92% to +1.87% | 27/60 |
| Closure calls vs Depth and size | Cold pricing call | +2.87% | -2.77% to +8.84% | 25/60 |
| Closure calls vs Depth and size | Warmed calls | -0.19% | -2.96% to +2.66% | 31/60 |
| Closure calls vs Depth and size | Report load | +0.54% | -2.56% to +3.74% | 17/36 |
| Closure calls vs Depth and size | Aggregation | +0.65% | -2.87% to +4.30% | 16/36 |
| Closure calls vs Guarded reads | Pricing load | +0.50% | -1.07% to +2.09% | 24/60 |
| Closure calls vs Guarded reads | Cold pricing call | +3.02% | -1.71% to +7.97% | 23/60 |
| Closure calls vs Guarded reads | Warmed calls | +2.12% | -2.35% to +6.80% | 31/60 |
| Closure calls vs Guarded reads | Report load | -0.47% | -3.48% to +2.62% | 19/36 |
| Closure calls vs Guarded reads | Aggregation | -2.06% | -5.81% to +1.85% | 19/36 |

## Suite medians in milliseconds

| Suite | Preview 24 | Depth and size | Guarded reads | Closure calls |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 198.470 | 198.560 | 198.535 | 199.415 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 181.470 | 180.160 | 178.450 | 185.400 |
| TodoMVC-WebComponents | 75.195 | 75.065 | 73.880 | 75.185 |
| TodoMVC-React-Complex-DOM | 235.120 | 213.570 | 211.380 | 213.710 |
| TodoMVC-React-Redux | 264.295 | 233.010 | 241.790 | 230.610 |
| TodoMVC-Backbone | 145.915 | 147.350 | 147.785 | 148.110 |
| TodoMVC-Angular-Complex-DOM | 228.325 | 232.290 | 236.360 | 230.850 |
| TodoMVC-Vue | 132.750 | 131.480 | 131.275 | 130.060 |
| TodoMVC-jQuery | 662.705 | 665.150 | 663.570 | 661.505 |
| TodoMVC-Preact-Complex-DOM | 67.210 | 68.535 | 68.620 | 67.710 |
| TodoMVC-Svelte-Complex-DOM | 55.310 | 57.570 | 55.490 | 57.255 |
| TodoMVC-Lit-Complex-DOM | 81.900 | 83.110 | 84.670 | 82.505 |
| NewsSite-Next | 340.030 | 331.060 | 327.240 | 326.055 |
| NewsSite-Nuxt | 295.145 | 298.785 | 290.605 | 302.200 |
| Editor-CodeMirror | 84.120 | 82.085 | 83.145 | 80.090 |
| Editor-TipTap | 262.915 | 260.635 | 261.015 | 254.415 |
| Charts-observable-plot | 237.550 | 239.485 | 237.320 | 241.945 |
| Charts-chartjs | 235.135 | 238.690 | 234.620 | 239.255 |
| React-Stockcharts-SVG | 491.785 | 468.875 | 470.605 | 452.020 |
| Perf-Dashboard | 238.250 | 235.895 | 241.710 | 234.665 |

## Input checks

All four builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The Linux captures use JPEG and may conceal small pixel differences.

[Session CSV](linux-dispatch24.csv) · [Page timings](linux-dispatch24-pages.csv)

- Preview 24 used SHA-256 `0075eba9ff85c0012e62ac9beb8681572b3117753a62925dc4ef1168f08da332`.
- Depth and size used SHA-256 `19ad59685d88f895ea02acd74ca1afe6a1bcb08bd2563d9739f80e2f8555a3bb`.
- Guarded reads used SHA-256 `f92a6831b8de86c956314c74903ac00ba0453f63fc84794f80e456dde1f2b28f`.
- Closure calls used SHA-256 `428d94ce25c079813a9b67b66fb0d9249ec8a0fa4a5fd6fc2a5131549b5d1602`.
