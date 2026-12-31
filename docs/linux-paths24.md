# Cached instruction coverage on Linux against Preview 24

The [previous build](https://github.com/sanderlingbrowser/sanderling/tree/c249297b8d637d314845118122cd288f456b7b40) kept the highest median at **7.976**. It beat Preview 24 in eight of eight rounds. Carrying forward instruction coverage cost 1.67% relative to that build. Shortening the learning period reduced the estimated loss to 0.42%. Both intervals include zero. I [removed the two experiments](https://github.com/sanderlingbrowser/sanderling/commit/edbccbac0155378a1636a501161d524590e04722) and kept the test cases.

The earlier scheduling build cut warmed pricing time by 12.87% relative to the release on this VM. Estimated report load time rose by 3.62%, with a wide interval from a 3.71% reduction to an 11.50% increase. The CPU here was an AMD EPYC 9V45. Only comparisons on the same host are paired.

## What changed in J8

When J8 reuses compiled code, the interpreter can miss instructions already executed by that code. Later recompilation can leave out a path that was covered before. [Cached paths](https://github.com/sanderlingbrowser/sanderling/commit/8ab5780ecc4d916592b8ef2b210a7e35dfcdf3c3) keeps one bit per instruction on the in-memory cache entry, marking instructions omitted from the earlier compilation. It reuses coverage after the bytecode matches, without carrying over object shapes or values. The file format stays the same. [Four calls](https://github.com/sanderlingbrowser/sanderling/commit/22b7ad2d064c25498ca1a76bfd3e3b3b12775e32) reduces the observation period from 16 to four calls when that information is available.

The [separate diagnostic builds](https://github.com/sanderlingbrowser/sanderling/actions/runs/52880489089) ran one full session each. On 18,188 cache hits, the new build preserved coverage of 564,699 out of 927,385 instructions. Recompilations requested for newly executed instructions fell from 897 to 779. Requests after failed assumptions rose from 411 to 583. Overall requests went from 6,241 to 6,286. The counts cover the whole diagnostic process, including page preparation. Neither run contributed a score.

Both [builds](https://github.com/sanderlingbrowser/sanderling/actions/runs/52880426285) passed 41 enabled Rust tests with two ignored per build. The [browser test](https://github.com/sanderlingbrowser/sanderling/blob/2a7339472fe4a81f57317bc47491769622dbc6e9/tests/j8-recompiled.js) revisits a function spanning multiple 64-instruction words and changes its prototypes, getters and exceptions between visits.

## Scores

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52882720973) compared each build directly with the [published Preview 24 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.24). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 1280 × 900 CSS pixel window with Mesa software graphics at scale 1.

All 32 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 18,560 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 24 | J · Depth and size | P · Cached paths | F · Four calls |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RJFP | 7.56003 | 7.62538 | 7.79754 | 7.82407 |
| 2 | JPRF | 7.31615 | 7.75091 | 7.69964 | 7.54133 |
| 3 | PFJR | 7.46049 | 7.82929 | 7.74165 | 8.21504 |
| 4 | FRPJ | 7.86665 | 8.17493 | 7.63531 | 7.78517 |
| 5 | RFJP | 7.70101 | 8.00263 | 8.01349 | 7.86420 |
| 6 | FPRJ | 7.97494 | 8.03920 | 8.17847 | 8.04952 |
| 7 | PJFR | 7.81744 | 8.04822 | 7.80376 | 8.10464 |
| 8 | JRPF | 7.57468 | 7.94921 | 7.49771 | 7.77367 |
| Median |  | 7.63784 | 7.97592 | 7.76959 | 7.84413 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| Depth and size vs Preview 24 | +3.52% | +1.95% to +5.12% | 8/8 | +1.91% | +3.83% |
| Cached paths vs Preview 24 | +1.79% | -0.59% to +4.23% | 5/8 | -0.53% | +2.24% |
| Four calls vs Preview 24 | +3.08% | +0.47% to +5.77% | 7/8 | +1.59% | +3.37% |
| Cached paths vs Depth and size | -1.67% | -4.36% to +1.10% | 3/8 | -2.39% | -1.53% |
| Four calls vs Depth and size | -0.42% | -2.99% to +2.21% | 4/8 | -0.31% | -0.44% |
| Four calls vs Cached paths | +1.27% | -1.27% to +3.86% | 5/8 | +2.13% | +1.10% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 24 | Depth and size | Cached paths | Four calls |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 176.327 | 174.756 | 174.112 | 175.528 |
| Cold pricing call | 5.730 | 5.545 | 5.760 | 5.815 |
| Warmed calls | 35.510 | 30.770 | 30.675 | 30.760 |
| Report load | 95.705 | 97.567 | 95.747 | 95.890 |
| Aggregation | 24.155 | 24.540 | 24.550 | 24.475 |

All 384 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| Depth and size vs Preview 24 | Pricing load | -3.04% | -6.00% to +0.03% | 39/60 |
| Depth and size vs Preview 24 | Cold pricing call | -3.43% | -9.38% to +2.90% | 33/60 |
| Depth and size vs Preview 24 | Warmed calls | -12.87% | -14.22% to -11.51% | 58/60 |
| Depth and size vs Preview 24 | Report load | +3.62% | -3.71% to +11.50% | 15/36 |
| Depth and size vs Preview 24 | Aggregation | +1.60% | -2.90% to +6.31% | 18/36 |
| Cached paths vs Preview 24 | Pricing load | -3.06% | -5.63% to -0.42% | 40/60 |
| Cached paths vs Preview 24 | Cold pricing call | +0.44% | -4.58% to +5.73% | 30/60 |
| Cached paths vs Preview 24 | Warmed calls | -12.59% | -13.73% to -11.44% | 59/60 |
| Cached paths vs Preview 24 | Report load | +0.59% | -3.40% to +4.74% | 17/36 |
| Cached paths vs Preview 24 | Aggregation | +1.68% | -1.17% to +4.61% | 13/36 |
| Four calls vs Preview 24 | Pricing load | -2.26% | -4.89% to +0.44% | 37/60 |
| Four calls vs Preview 24 | Cold pricing call | +1.22% | -5.16% to +8.03% | 28/60 |
| Four calls vs Preview 24 | Warmed calls | -11.99% | -13.65% to -10.29% | 58/60 |
| Four calls vs Preview 24 | Report load | +0.94% | -1.87% to +3.84% | 17/36 |
| Four calls vs Preview 24 | Aggregation | +0.63% | -1.46% to +2.76% | 17/36 |
| Cached paths vs Depth and size | Pricing load | -0.03% | -2.11% to +2.09% | 30/60 |
| Cached paths vs Depth and size | Cold pricing call | +4.02% | -2.40% to +10.85% | 26/60 |
| Cached paths vs Depth and size | Warmed calls | +0.32% | -0.98% to +1.64% | 28/60 |
| Cached paths vs Depth and size | Report load | -2.93% | -9.24% to +3.83% | 19/36 |
| Cached paths vs Depth and size | Aggregation | +0.08% | -3.89% to +4.21% | 15/36 |
| Four calls vs Depth and size | Pricing load | +0.80% | -1.29% to +2.93% | 26/60 |
| Four calls vs Depth and size | Cold pricing call | +4.82% | -0.73% to +10.68% | 22/60 |
| Four calls vs Depth and size | Warmed calls | +1.02% | -0.93% to +3.01% | 25/60 |
| Four calls vs Depth and size | Report load | -2.58% | -9.64% to +5.02% | 19/36 |
| Four calls vs Depth and size | Aggregation | -0.96% | -5.59% to +3.90% | 18/36 |
| Four calls vs Cached paths | Pricing load | +0.83% | -0.95% to +2.63% | 27/60 |
| Four calls vs Cached paths | Cold pricing call | +0.78% | -4.98% to +6.88% | 31/60 |
| Four calls vs Cached paths | Warmed calls | +0.69% | -0.91% to +2.32% | 29/60 |
| Four calls vs Cached paths | Report load | +0.35% | -2.93% to +3.75% | 19/36 |
| Four calls vs Cached paths | Aggregation | -1.04% | -4.41% to +2.46% | 21/36 |

## Suite medians in milliseconds

| Suite | Preview 24 | Depth and size | Cached paths | Four calls |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 129.685 | 126.625 | 129.755 | 128.800 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 127.250 | 123.875 | 128.665 | 125.255 |
| TodoMVC-WebComponents | 46.865 | 45.235 | 46.755 | 45.825 |
| TodoMVC-React-Complex-DOM | 146.505 | 129.590 | 127.560 | 127.395 |
| TodoMVC-React-Redux | 163.015 | 141.225 | 139.485 | 136.705 |
| TodoMVC-Backbone | 92.185 | 92.150 | 92.760 | 92.720 |
| TodoMVC-Angular-Complex-DOM | 146.865 | 142.250 | 143.590 | 141.275 |
| TodoMVC-Vue | 84.700 | 83.510 | 85.895 | 88.260 |
| TodoMVC-jQuery | 436.475 | 424.195 | 425.860 | 425.625 |
| TodoMVC-Preact-Complex-DOM | 51.540 | 51.280 | 51.155 | 50.750 |
| TodoMVC-Svelte-Complex-DOM | 46.000 | 45.340 | 48.710 | 47.780 |
| TodoMVC-Lit-Complex-DOM | 60.520 | 58.590 | 60.005 | 59.555 |
| NewsSite-Next | 229.755 | 225.900 | 213.670 | 208.780 |
| NewsSite-Nuxt | 187.620 | 181.925 | 184.630 | 180.900 |
| Editor-CodeMirror | 59.130 | 55.595 | 59.660 | 56.100 |
| Editor-TipTap | 196.680 | 192.730 | 198.580 | 197.005 |
| Charts-observable-plot | 172.610 | 170.775 | 169.510 | 166.840 |
| Charts-chartjs | 149.975 | 146.590 | 148.370 | 147.625 |
| React-Stockcharts-SVG | 339.925 | 326.720 | 335.015 | 328.815 |
| Perf-Dashboard | 162.875 | 158.480 | 161.955 | 161.390 |

## Input checks

All four builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The Linux captures use JPEG and may conceal small pixel differences.

[Session CSV](linux-paths24.csv) · [Page timings](linux-paths24-pages.csv)

- Preview 24 used SHA-256 `0075eba9ff85c0012e62ac9beb8681572b3117753a62925dc4ef1168f08da332`.
- Depth and size used SHA-256 `19ad59685d88f895ea02acd74ca1afe6a1bcb08bd2563d9739f80e2f8555a3bb`.
- Cached paths used SHA-256 `72ea3176ec8810c08f17be47959fe4a82c4056ec12ad6d3330cee2ea79d08629`.
- Four calls used SHA-256 `66a124ef36fcea947e97ee8e2e017225ba7b5d78027e0847ab516c4d4fc1d3f8`.
