# Recompilation on Windows against Preview 24

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52867013891) compared each build directly with the [published Preview 24 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.24). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 850 × 650 CSS pixel window with Mesa software graphics at scale 1.

All 32 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 18,560 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 24 | A · PR 9 on 24 | B · Depth | C · Depth and size |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RACB | 5.00225 | 5.05672 | 5.08786 | 5.08444 |
| 2 | ABRC | 5.05167 | 4.99661 | 5.05587 | 5.12744 |
| 3 | BCAR | 5.01813 | 5.04997 | 5.00895 | 5.14386 |
| 4 | CRBA | 5.00345 | 5.16985 | 5.05882 | 5.08789 |
| 5 | RCAB | 5.01792 | 5.05321 | 5.00137 | 5.08377 |
| 6 | CBRA | 5.03953 | 5.10541 | 5.02218 | 5.05872 |
| 7 | BACR | 5.03770 | 5.04555 | 5.04919 | 5.09118 |
| 8 | ARBC | 4.98335 | 5.04222 | 5.02705 | 4.98818 |
| Median |  | 5.01802 | 5.05159 | 5.03812 | 5.08617 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| PR 9 on 24 vs Preview 24 | +0.91% | -0.12% to +1.95% | 7/8 | -0.30% | +1.12% |
| Depth vs Preview 24 | +0.39% | -0.24% to +1.02% | 5/8 | -0.32% | +0.52% |
| Depth and size vs Preview 24 | +1.27% | +0.63% to +1.91% | 8/8 | -0.12% | +1.52% |
| Depth vs PR 9 on 24 | -0.51% | -1.44% to +0.43% | 3/8 | -0.01% | -0.60% |
| Depth and size vs Depth | +0.88% | -0.01% to +1.77% | 6/8 | +0.19% | +1.00% |
| Depth and size vs PR 9 on 24 | +0.36% | -0.86% to +1.60% | 5/8 | +0.18% | +0.39% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 24 | PR 9 on 24 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 230.793 | 226.160 | 224.978 | 223.460 |
| Cold pricing call | 7.640 | 7.740 | 7.675 | 7.700 |
| Warmed calls | 53.735 | 46.165 | 46.210 | 46.195 |
| Report load | 114.319 | 114.810 | 117.903 | 117.193 |
| Aggregation | 41.170 | 40.795 | 42.645 | 38.835 |

All 384 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 24 vs Preview 24 | Pricing load | -10.59% | -18.16% to -2.32% | 35/60 |
| PR 9 on 24 vs Preview 24 | Cold pricing call | -0.12% | -4.60% to +4.56% | 21/60 |
| PR 9 on 24 vs Preview 24 | Warmed calls | -16.26% | -17.77% to -14.73% | 60/60 |
| PR 9 on 24 vs Preview 24 | Report load | +0.42% | -3.87% to +4.89% | 18/36 |
| PR 9 on 24 vs Preview 24 | Aggregation | -0.28% | -6.61% to +6.48% | 19/36 |
| Depth vs Preview 24 | Pricing load | -14.60% | -22.69% to -5.66% | 35/60 |
| Depth vs Preview 24 | Cold pricing call | -1.41% | -5.40% to +2.75% | 25/60 |
| Depth vs Preview 24 | Warmed calls | -15.68% | -16.85% to -14.48% | 60/60 |
| Depth vs Preview 24 | Report load | +2.98% | -1.89% to +8.10% | 15/36 |
| Depth vs Preview 24 | Aggregation | +3.02% | -3.37% to +9.83% | 19/36 |
| Depth and size vs Preview 24 | Pricing load | -13.39% | -21.05% to -4.99% | 38/60 |
| Depth and size vs Preview 24 | Cold pricing call | -0.55% | -5.32% to +4.45% | 23/60 |
| Depth and size vs Preview 24 | Warmed calls | -15.62% | -17.31% to -13.89% | 59/60 |
| Depth and size vs Preview 24 | Report load | +1.03% | -3.64% to +5.93% | 16/36 |
| Depth and size vs Preview 24 | Aggregation | -1.80% | -8.42% to +5.30% | 22/36 |
| Depth vs PR 9 on 24 | Pricing load | -4.48% | -9.52% to +0.84% | 33/60 |
| Depth vs PR 9 on 24 | Cold pricing call | -1.29% | -4.98% to +2.55% | 37/60 |
| Depth vs PR 9 on 24 | Warmed calls | +0.70% | -1.45% to +2.91% | 26/60 |
| Depth vs PR 9 on 24 | Report load | +2.56% | -1.23% to +6.49% | 12/36 |
| Depth vs PR 9 on 24 | Aggregation | +3.30% | -2.03% to +8.93% | 14/36 |
| Depth and size vs Depth | Pricing load | +1.41% | -3.84% to +6.96% | 25/60 |
| Depth and size vs Depth | Cold pricing call | +0.87% | -2.35% to +4.19% | 27/60 |
| Depth and size vs Depth | Warmed calls | +0.07% | -2.07% to +2.26% | 26/60 |
| Depth and size vs Depth | Report load | -1.89% | -5.95% to +2.34% | 19/36 |
| Depth and size vs Depth | Aggregation | -4.67% | -9.03% to -0.11% | 22/36 |
| Depth and size vs PR 9 on 24 | Pricing load | -3.13% | -7.74% to +1.70% | 37/60 |
| Depth and size vs PR 9 on 24 | Cold pricing call | -0.43% | -3.73% to +2.98% | 35/60 |
| Depth and size vs PR 9 on 24 | Warmed calls | +0.77% | -1.79% to +3.40% | 27/60 |
| Depth and size vs PR 9 on 24 | Report load | +0.61% | -2.72% to +4.07% | 18/36 |
| Depth and size vs PR 9 on 24 | Aggregation | -1.52% | -7.20% to +4.50% | 23/36 |

## Suite medians in milliseconds

| Suite | Preview 24 | PR 9 on 24 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 211.735 | 209.460 | 213.525 | 214.740 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 198.390 | 193.285 | 198.085 | 199.850 |
| TodoMVC-WebComponents | 75.940 | 73.850 | 76.030 | 75.215 |
| TodoMVC-React-Complex-DOM | 234.340 | 233.745 | 231.130 | 214.630 |
| TodoMVC-React-Redux | 265.940 | 259.510 | 266.445 | 244.595 |
| TodoMVC-Backbone | 155.975 | 155.585 | 155.575 | 154.025 |
| TodoMVC-Angular-Complex-DOM | 235.285 | 235.265 | 234.525 | 235.355 |
| TodoMVC-Vue | 133.135 | 132.305 | 134.155 | 132.850 |
| TodoMVC-jQuery | 695.210 | 691.460 | 699.345 | 695.440 |
| TodoMVC-Preact-Complex-DOM | 72.750 | 72.790 | 73.440 | 73.540 |
| TodoMVC-Svelte-Complex-DOM | 55.785 | 54.985 | 55.440 | 56.040 |
| TodoMVC-Lit-Complex-DOM | 86.790 | 84.980 | 87.015 | 87.465 |
| NewsSite-Next | 354.565 | 347.480 | 355.480 | 353.095 |
| NewsSite-Nuxt | 309.200 | 308.705 | 310.100 | 302.205 |
| Editor-CodeMirror | 94.540 | 92.775 | 92.285 | 89.980 |
| Editor-TipTap | 250.265 | 248.500 | 245.775 | 248.115 |
| Charts-observable-plot | 229.280 | 227.315 | 225.645 | 229.305 |
| Charts-chartjs | 250.865 | 249.070 | 247.405 | 254.145 |
| React-Stockcharts-SVG | 456.610 | 452.085 | 444.560 | 427.580 |
| Perf-Dashboard | 239.910 | 237.770 | 241.195 | 241.225 |

## Input checks

All four builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The mixed-image comparisons use RGB PNG.

[Session CSV](windows-tier24.csv) · [Page timings](windows-tier24-pages.csv)

- Preview 24 used SHA-256 `c57079b710bea561902e43140ab23e622eb4c7c9b0ae2f87d19c8737a26ea359`.
- PR 9 on 24 used SHA-256 `1e78209de069f7285f25060ac6fc6a2b66037fbdff951f2aaf4fd1d12c618cba`.
- Depth used SHA-256 `34cfa36c954625b38752762a40a0d14f178c647fa999136dbe548be2e4e06d00`.
- Depth and size used SHA-256 `507e7d07a777b81ba41bf60c08eeefe773687497327b0f7bd4429585a01417f7`.
