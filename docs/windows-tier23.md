# Recompilation on Windows against Preview 23

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52859928071) compared each build directly with the [published Preview 23 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.23). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 850 × 650 CSS pixel window with Mesa software graphics at scale 1.

All 16 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 9,280 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 23 | A · PR 9 on 23 | B · Depth | C · Depth and size |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RACB | 6.19984 | 6.24682 | 6.41411 | 6.27730 |
| 2 | ABRC | 6.58888 | 6.55970 | 6.57965 | 6.43142 |
| 3 | BCAR | 6.60196 | 6.35668 | 6.31068 | 6.63829 |
| 4 | CRBA | 6.35404 | 6.29928 | 6.42371 | 6.72970 |
| Median |  | 6.47146 | 6.32798 | 6.41891 | 6.53486 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| PR 9 on 23 vs Preview 23 | -1.08% | -4.07% to +2.00% | 1/4 | -0.66% | -1.15% |
| Depth vs Preview 23 | -0.04% | -5.19% to +5.38% | 2/4 | +0.39% | -0.12% |
| Depth and size vs Preview 23 | +1.29% | -4.01% to +6.87% | 3/4 | +0.57% | +1.42% |
| Depth vs PR 9 on 23 | +1.05% | -1.39% to +3.55% | 3/4 | +1.05% | +1.05% |
| Depth and size vs Depth | +1.33% | -5.05% to +8.14% | 2/4 | +0.18% | +1.54% |
| Depth and size vs PR 9 on 23 | +2.39% | -3.68% to +8.85% | 3/4 | +1.24% | +2.60% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 23 | PR 9 on 23 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 179.166 | 175.872 | 179.111 | 177.150 |
| Cold pricing call | 5.935 | 5.980 | 6.045 | 6.020 |
| Warmed calls | 41.090 | 36.310 | 36.375 | 36.560 |
| Report load | 92.987 | 90.642 | 90.265 | 92.346 |
| Aggregation | 28.650 | 27.845 | 27.130 | 27.450 |

All 384 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 23 vs Preview 23 | Pricing load | -15.84% | -21.92% to -9.28% | 38/60 |
| PR 9 on 23 vs Preview 23 | Cold pricing call | -2.21% | -6.76% to +2.56% | 31/60 |
| PR 9 on 23 vs Preview 23 | Warmed calls | -12.75% | -14.63% to -10.83% | 59/60 |
| PR 9 on 23 vs Preview 23 | Report load | +0.85% | -3.34% to +5.22% | 22/36 |
| PR 9 on 23 vs Preview 23 | Aggregation | -1.85% | -3.72% to +0.05% | 20/36 |
| Depth vs Preview 23 | Pricing load | -11.25% | -18.45% to -3.42% | 30/60 |
| Depth vs Preview 23 | Cold pricing call | -0.22% | -4.64% to +4.41% | 22/60 |
| Depth vs Preview 23 | Warmed calls | -12.49% | -14.10% to -10.86% | 58/60 |
| Depth vs Preview 23 | Report load | -0.60% | -5.49% to +4.53% | 20/36 |
| Depth vs Preview 23 | Aggregation | -5.16% | -7.96% to -2.28% | 28/36 |
| Depth and size vs Preview 23 | Pricing load | -15.85% | -21.83% to -9.40% | 35/60 |
| Depth and size vs Preview 23 | Cold pricing call | -2.86% | -6.43% to +0.85% | 23/60 |
| Depth and size vs Preview 23 | Warmed calls | -12.76% | -14.19% to -11.32% | 60/60 |
| Depth and size vs Preview 23 | Report load | -0.11% | -3.04% to +2.90% | 18/36 |
| Depth and size vs Preview 23 | Aggregation | -3.49% | -5.99% to -0.93% | 25/36 |
| Depth vs PR 9 on 23 | Pricing load | +5.45% | +1.11% to +9.98% | 19/60 |
| Depth vs PR 9 on 23 | Cold pricing call | +2.04% | -2.08% to +6.33% | 23/60 |
| Depth vs PR 9 on 23 | Warmed calls | +0.30% | -1.38% to +2.01% | 26/60 |
| Depth vs PR 9 on 23 | Report load | -1.44% | -6.23% to +3.59% | 19/36 |
| Depth vs PR 9 on 23 | Aggregation | -3.37% | -6.29% to -0.36% | 23/36 |
| Depth and size vs Depth | Pricing load | -5.18% | -9.16% to -1.02% | 39/60 |
| Depth and size vs Depth | Cold pricing call | -2.65% | -5.63% to +0.42% | 28/60 |
| Depth and size vs Depth | Warmed calls | -0.31% | -2.00% to +1.41% | 26/60 |
| Depth and size vs Depth | Report load | +0.50% | -4.30% to +5.54% | 13/36 |
| Depth and size vs Depth | Aggregation | +1.76% | -1.46% to +5.08% | 15/36 |
| Depth and size vs PR 9 on 23 | Pricing load | -0.01% | -2.32% to +2.35% | 32/60 |
| Depth and size vs PR 9 on 23 | Cold pricing call | -0.67% | -2.96% to +1.68% | 22/60 |
| Depth and size vs PR 9 on 23 | Warmed calls | -0.01% | -1.34% to +1.34% | 25/60 |
| Depth and size vs PR 9 on 23 | Report load | -0.95% | -5.33% to +3.63% | 15/36 |
| Depth and size vs PR 9 on 23 | Aggregation | -1.67% | -4.09% to +0.81% | 18/36 |

## Suite medians in milliseconds

| Suite | Preview 23 | PR 9 on 23 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 166.615 | 168.045 | 165.305 | 165.655 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 161.005 | 165.515 | 162.095 | 159.615 |
| TodoMVC-WebComponents | 59.425 | 55.375 | 58.180 | 57.495 |
| TodoMVC-React-Complex-DOM | 177.030 | 179.885 | 175.345 | 164.370 |
| TodoMVC-React-Redux | 201.135 | 202.175 | 198.210 | 183.895 |
| TodoMVC-Backbone | 116.620 | 117.235 | 116.035 | 115.545 |
| TodoMVC-Angular-Complex-DOM | 177.345 | 176.890 | 174.635 | 176.290 |
| TodoMVC-Vue | 97.955 | 99.735 | 99.170 | 97.680 |
| TodoMVC-jQuery | 569.660 | 557.990 | 567.375 | 561.775 |
| TodoMVC-Preact-Complex-DOM | 53.165 | 58.175 | 55.815 | 55.805 |
| TodoMVC-Svelte-Complex-DOM | 46.900 | 48.100 | 48.015 | 47.365 |
| TodoMVC-Lit-Complex-DOM | 66.415 | 68.465 | 66.850 | 67.440 |
| NewsSite-Next | 275.860 | 273.095 | 273.705 | 277.710 |
| NewsSite-Nuxt | 229.985 | 232.935 | 235.125 | 229.550 |
| Editor-CodeMirror | 76.530 | 76.325 | 78.895 | 72.780 |
| Editor-TipTap | 206.465 | 212.865 | 209.870 | 209.300 |
| Charts-observable-plot | 188.895 | 189.805 | 193.030 | 188.595 |
| Charts-chartjs | 188.685 | 192.210 | 188.845 | 189.510 |
| React-Stockcharts-SVG | 385.390 | 383.475 | 377.660 | 371.590 |
| Perf-Dashboard | 193.585 | 193.755 | 193.900 | 195.465 |

## Input checks

The three source builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The mixed-image comparisons use RGB PNG.

[Session CSV](windows-tier23.csv) · [Page timings](windows-tier23-pages.csv)

- Preview 23 used SHA-256 `6f2e32a83296f6afaf3416efe859d411d4eba61a464ddf26ca24dbea70b427e7`.
- PR 9 on 23 used SHA-256 `28796b19439f6184bc5020806d799977c37a11cb51044ccea4cbcea7627f925c`.
- Depth used SHA-256 `009747e8e7f8f918b65e7ae9553e7cfa1c97063330332966da3263ff02e12248`.
- Depth and size used SHA-256 `5ba550c80fdd7a58931a8a30701940e170d6e27f267f8a22ada44d34102a33d5`.
