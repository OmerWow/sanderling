# Recompilation on Windows against Preview 25

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52904855680) compared each build directly with the [published Preview 25 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.25). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 850 × 650 CSS pixel window with Mesa software graphics at scale 1.

All 32 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 18,560 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 25 | A · PR 9 on 25 | B · Depth | C · Depth and size |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RACB | 8.38748 | 8.36292 | 8.34956 | 8.49647 |
| 2 | ABRC | 8.44536 | 8.34513 | 8.42883 | 8.67249 |
| 3 | BCAR | 8.58612 | 8.77851 | 8.69200 | 8.73475 |
| 4 | CRBA | 8.65333 | 8.39024 | 8.50202 | 8.92942 |
| 5 | RCAB | 8.43324 | 8.45756 | 8.60615 | 8.62647 |
| 6 | CBRA | 8.65515 | 8.60252 | 8.78293 | 8.67004 |
| 7 | BACR | 8.70818 | 8.58553 | 8.71164 | 8.84167 |
| 8 | ARBC | 7.88953 | 8.09405 | 7.99630 | 8.41372 |
| Median |  | 8.51574 | 8.42390 | 8.55409 | 8.67126 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| PR 9 on 25 vs Preview 25 | -0.19% | -1.75% to +1.39% | 3/8 | +0.46% | -0.32% |
| Depth vs Preview 25 | +0.46% | -0.60% to +1.53% | 5/8 | +0.59% | +0.44% |
| Depth and size vs Preview 25 | +2.43% | +0.84% to +4.04% | 8/8 | -0.77% | +2.99% |
| Depth vs PR 9 on 25 | +0.66% | -0.41% to +1.73% | 5/8 | +0.12% | +0.75% |
| Depth and size vs Depth | +1.96% | +0.06% to +3.89% | 7/8 | -1.35% | +2.55% |
| Depth and size vs PR 9 on 25 | +2.63% | +0.84% to +4.44% | 7/8 | -1.23% | +3.32% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 25 | PR 9 on 25 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 145.350 | 136.772 | 136.198 | 140.510 |
| Cold pricing call | 4.260 | 4.370 | 4.385 | 4.385 |
| Warmed calls | 30.110 | 26.730 | 27.015 | 27.255 |
| Report load | 82.883 | 82.246 | 83.737 | 82.554 |
| Aggregation | 21.675 | 21.075 | 21.280 | 21.330 |

All 384 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 25 vs Preview 25 | Pricing load | -3.10% | -6.13% to +0.02% | 45/60 |
| PR 9 on 25 vs Preview 25 | Cold pricing call | +1.31% | -2.72% to +5.51% | 22/60 |
| PR 9 on 25 vs Preview 25 | Warmed calls | -10.36% | -12.48% to -8.19% | 56/60 |
| PR 9 on 25 vs Preview 25 | Report load | -1.65% | -5.43% to +2.28% | 21/36 |
| PR 9 on 25 vs Preview 25 | Aggregation | -1.81% | -4.83% to +1.30% | 20/36 |
| Depth vs Preview 25 | Pricing load | -5.30% | -7.31% to -3.24% | 46/60 |
| Depth vs Preview 25 | Cold pricing call | +2.89% | -1.69% to +7.67% | 17/60 |
| Depth vs Preview 25 | Warmed calls | -9.51% | -10.73% to -8.26% | 58/60 |
| Depth vs Preview 25 | Report load | -0.62% | -6.26% to +5.36% | 18/36 |
| Depth vs Preview 25 | Aggregation | +0.03% | -4.11% to +4.34% | 21/36 |
| Depth and size vs Preview 25 | Pricing load | -1.40% | -4.23% to +1.52% | 39/60 |
| Depth and size vs Preview 25 | Cold pricing call | +2.45% | -1.65% to +6.72% | 18/60 |
| Depth and size vs Preview 25 | Warmed calls | -9.36% | -11.04% to -7.66% | 55/60 |
| Depth and size vs Preview 25 | Report load | -0.24% | -4.74% to +4.47% | 16/36 |
| Depth and size vs Preview 25 | Aggregation | -1.51% | -4.55% to +1.63% | 19/36 |
| Depth vs PR 9 on 25 | Pricing load | -2.27% | -5.27% to +0.84% | 29/60 |
| Depth vs PR 9 on 25 | Cold pricing call | +1.55% | -3.19% to +6.54% | 29/60 |
| Depth vs PR 9 on 25 | Warmed calls | +0.95% | -1.65% to +3.62% | 27/60 |
| Depth vs PR 9 on 25 | Report load | +1.05% | -4.74% to +7.19% | 16/36 |
| Depth vs PR 9 on 25 | Aggregation | +1.87% | -0.79% to +4.61% | 17/36 |
| Depth and size vs Depth | Pricing load | +4.12% | +1.45% to +6.85% | 23/60 |
| Depth and size vs Depth | Cold pricing call | -0.42% | -4.64% to +3.98% | 30/60 |
| Depth and size vs Depth | Warmed calls | +0.16% | -1.68% to +2.03% | 30/60 |
| Depth and size vs Depth | Report load | +0.38% | -5.47% to +6.59% | 21/36 |
| Depth and size vs Depth | Aggregation | -1.53% | -4.23% to +1.24% | 17/36 |
| Depth and size vs PR 9 on 25 | Pricing load | +1.76% | -1.93% to +5.59% | 29/60 |
| Depth and size vs PR 9 on 25 | Cold pricing call | +1.12% | -3.00% to +5.42% | 26/60 |
| Depth and size vs PR 9 on 25 | Warmed calls | +1.11% | -1.68% to +3.99% | 24/60 |
| Depth and size vs PR 9 on 25 | Report load | +1.43% | -2.36% to +5.37% | 17/36 |
| Depth and size vs PR 9 on 25 | Aggregation | +0.31% | -1.37% to +2.02% | 17/36 |

## Suite medians in milliseconds

| Suite | Preview 25 | PR 9 on 25 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 120.615 | 120.735 | 118.500 | 119.880 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 122.375 | 122.170 | 120.115 | 122.100 |
| TodoMVC-WebComponents | 40.830 | 40.025 | 39.910 | 39.720 |
| TodoMVC-React-Complex-DOM | 129.765 | 133.760 | 126.225 | 117.980 |
| TodoMVC-React-Redux | 144.130 | 144.935 | 141.405 | 125.570 |
| TodoMVC-Backbone | 83.010 | 81.265 | 82.545 | 80.435 |
| TodoMVC-Angular-Complex-DOM | 129.000 | 130.380 | 127.550 | 126.985 |
| TodoMVC-Vue | 73.100 | 73.035 | 73.575 | 72.480 |
| TodoMVC-jQuery | 416.315 | 413.345 | 411.325 | 410.835 |
| TodoMVC-Preact-Complex-DOM | 41.525 | 43.040 | 43.175 | 41.290 |
| TodoMVC-Svelte-Complex-DOM | 36.610 | 37.550 | 37.930 | 37.110 |
| TodoMVC-Lit-Complex-DOM | 49.380 | 51.085 | 50.740 | 50.315 |
| NewsSite-Next | 210.550 | 215.390 | 212.050 | 210.370 |
| NewsSite-Nuxt | 171.890 | 170.710 | 172.935 | 165.295 |
| Editor-CodeMirror | 59.175 | 59.835 | 60.615 | 57.385 |
| Editor-TipTap | 175.240 | 176.920 | 176.275 | 172.630 |
| Charts-observable-plot | 150.910 | 149.220 | 149.450 | 149.235 |
| Charts-chartjs | 146.150 | 144.790 | 142.905 | 143.960 |
| React-Stockcharts-SVG | 286.675 | 287.935 | 279.690 | 271.405 |
| Perf-Dashboard | 153.970 | 153.175 | 154.065 | 150.985 |

## Input checks

All four builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The mixed-image comparisons use RGB PNG.

[Session CSV](windows-tier25.csv) · [Page timings](windows-tier25-pages.csv)

- Preview 25 used SHA-256 `3faeeee6983212ec3096d33c403a805d3e16d65d150d673536e89ee6ea38492f`.
- PR 9 on 25 used SHA-256 `476ed4d7dcd1aa76e85eba4d65f1a87e4f51d1647c17a296d9fe70e7ace2ebdc`.
- Depth used SHA-256 `1a5dfd72a993342a7c3428b4e25b4b18952ad40ea78f8334951aff550dde27d0`.
- Depth and size used SHA-256 `6fdb145a028c04f059aeb907f3b8bf2dad7120fa52d4d916fb9df27a0cc53393`.
