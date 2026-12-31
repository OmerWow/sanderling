# Recompilation on Linux against Preview 25

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52904423298) compared each build directly with the [published Preview 25 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.25). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 1280 × 900 CSS pixel window with Mesa software graphics at scale 1.

All 32 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 18,560 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 25 | J · PR 9 on 25 | D · Depth | S · Depth and size |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RJSD | 6.64120 | 6.64309 | 6.80597 | 6.76900 |
| 2 | JDRS | 6.96421 | 7.04071 | 6.91549 | 7.12848 |
| 3 | DSJR | 6.95292 | 7.01974 | 6.98022 | 7.01784 |
| 4 | SRDJ | 6.81544 | 7.00265 | 6.91179 | 7.30594 |
| 5 | RSJD | 6.87097 | 6.78588 | 6.83093 | 6.86692 |
| 6 | SDRJ | 7.03567 | 6.96241 | 7.16049 | 7.14378 |
| 7 | DJSR | 6.89645 | 7.04601 | 6.89670 | 7.12158 |
| 8 | JRDS | 6.87793 | 6.79917 | 6.79212 | 6.92171 |
| Median |  | 6.88719 | 6.98253 | 6.90424 | 7.06971 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| PR 9 on 25 vs Preview 25 | +0.44% | -0.84% to +1.73% | 5/8 | -1.33% | +0.78% |
| Depth vs Preview 25 | +0.43% | -0.67% to +1.55% | 5/8 | -0.23% | +0.56% |
| Depth and size vs Preview 25 | +2.20% | +0.36% to +4.08% | 7/8 | +0.18% | +2.60% |
| Depth vs PR 9 on 25 | -0.00% | -1.54% to +1.56% | 3/8 | +1.11% | -0.22% |
| Depth and size vs PR 9 on 25 | +1.76% | +0.69% to +2.83% | 7/8 | +1.53% | +1.80% |
| Depth and size vs Depth | +1.76% | +0.00% to +3.55% | 6/8 | +0.42% | +2.03% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 25 | PR 9 on 25 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 205.366 | 199.237 | 197.136 | 197.340 |
| Cold pricing call | 7.130 | 7.025 | 7.615 | 7.240 |
| Warmed calls | 41.300 | 35.885 | 35.470 | 35.610 |
| Report load | 106.101 | 105.600 | 106.948 | 107.456 |
| Aggregation | 28.760 | 28.220 | 28.355 | 28.535 |

All 384 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 25 vs Preview 25 | Pricing load | -3.95% | -5.41% to -2.47% | 47/60 |
| PR 9 on 25 vs Preview 25 | Cold pricing call | -3.26% | -8.04% to +1.76% | 33/60 |
| PR 9 on 25 vs Preview 25 | Warmed calls | -14.96% | -16.80% to -13.08% | 58/60 |
| PR 9 on 25 vs Preview 25 | Report load | +1.69% | -0.58% to +4.02% | 11/36 |
| PR 9 on 25 vs Preview 25 | Aggregation | -2.73% | -5.08% to -0.32% | 25/36 |
| Depth vs Preview 25 | Pricing load | -4.70% | -6.19% to -3.19% | 50/60 |
| Depth vs Preview 25 | Cold pricing call | +2.52% | -3.41% to +8.81% | 28/60 |
| Depth vs Preview 25 | Warmed calls | -17.23% | -19.26% to -15.16% | 59/60 |
| Depth vs Preview 25 | Report load | +2.37% | -0.12% to +4.93% | 13/36 |
| Depth vs Preview 25 | Aggregation | -0.97% | -4.83% to +3.03% | 23/36 |
| Depth and size vs Preview 25 | Pricing load | -4.53% | -6.31% to -2.71% | 48/60 |
| Depth and size vs Preview 25 | Cold pricing call | -0.35% | -5.24% to +4.79% | 28/60 |
| Depth and size vs Preview 25 | Warmed calls | -16.96% | -19.26% to -14.60% | 58/60 |
| Depth and size vs Preview 25 | Report load | +3.51% | +1.34% to +5.72% | 12/36 |
| Depth and size vs Preview 25 | Aggregation | -0.66% | -3.30% to +2.06% | 19/36 |
| Depth vs PR 9 on 25 | Pricing load | -0.77% | -1.92% to +0.38% | 35/60 |
| Depth vs PR 9 on 25 | Cold pricing call | +5.98% | +2.35% to +9.74% | 20/60 |
| Depth vs PR 9 on 25 | Warmed calls | -2.67% | -5.55% to +0.29% | 38/60 |
| Depth vs PR 9 on 25 | Report load | +0.67% | -1.73% to +3.13% | 15/36 |
| Depth vs PR 9 on 25 | Aggregation | +1.81% | -1.83% to +5.58% | 14/36 |
| Depth and size vs PR 9 on 25 | Pricing load | -0.59% | -1.83% to +0.66% | 29/60 |
| Depth and size vs PR 9 on 25 | Cold pricing call | +3.01% | -1.52% to +7.75% | 24/60 |
| Depth and size vs PR 9 on 25 | Warmed calls | -2.35% | -5.35% to +0.74% | 38/60 |
| Depth and size vs PR 9 on 25 | Report load | +1.79% | -0.97% to +4.62% | 15/36 |
| Depth and size vs PR 9 on 25 | Aggregation | +2.13% | -0.35% to +4.67% | 13/36 |
| Depth and size vs Depth | Pricing load | +0.18% | -1.14% to +1.52% | 30/60 |
| Depth and size vs Depth | Cold pricing call | -2.80% | -7.17% to +1.78% | 34/60 |
| Depth and size vs Depth | Warmed calls | +0.33% | -3.19% to +3.98% | 26/60 |
| Depth and size vs Depth | Report load | +1.11% | -2.28% to +4.61% | 18/36 |
| Depth and size vs Depth | Aggregation | +0.32% | -3.28% to +4.05% | 13/36 |

## Suite medians in milliseconds

| Suite | Preview 25 | PR 9 on 25 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 159.405 | 157.300 | 159.465 | 148.465 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 151.370 | 144.540 | 152.020 | 142.715 |
| TodoMVC-WebComponents | 52.180 | 51.915 | 51.525 | 51.405 |
| TodoMVC-React-Complex-DOM | 172.695 | 174.315 | 166.430 | 154.045 |
| TodoMVC-React-Redux | 190.435 | 191.730 | 188.795 | 174.160 |
| TodoMVC-Backbone | 107.740 | 107.410 | 106.535 | 106.755 |
| TodoMVC-Angular-Complex-DOM | 174.935 | 172.740 | 173.980 | 170.970 |
| TodoMVC-Vue | 95.515 | 92.970 | 93.890 | 92.470 |
| TodoMVC-jQuery | 522.170 | 522.315 | 523.090 | 509.045 |
| TodoMVC-Preact-Complex-DOM | 52.810 | 53.600 | 52.095 | 52.180 |
| TodoMVC-Svelte-Complex-DOM | 44.775 | 44.185 | 44.375 | 44.025 |
| TodoMVC-Lit-Complex-DOM | 61.620 | 62.005 | 62.035 | 60.595 |
| NewsSite-Next | 247.080 | 243.430 | 246.230 | 243.915 |
| NewsSite-Nuxt | 214.810 | 216.925 | 216.560 | 208.325 |
| Editor-CodeMirror | 63.840 | 59.670 | 59.400 | 58.725 |
| Editor-TipTap | 209.350 | 210.665 | 201.625 | 201.480 |
| Charts-observable-plot | 191.490 | 189.995 | 193.695 | 187.315 |
| Charts-chartjs | 178.455 | 177.005 | 175.755 | 173.880 |
| React-Stockcharts-SVG | 359.205 | 370.135 | 366.180 | 357.725 |
| Perf-Dashboard | 174.245 | 173.495 | 173.915 | 176.390 |

## Input checks

All four builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The Linux captures use JPEG and may conceal small pixel differences.

[Session CSV](linux-tier25.csv) · [Page timings](linux-tier25-pages.csv)

- Preview 25 used SHA-256 `2d64689924ac3515ffa772636fa3f5c1041e682397dc2bf839565459b049cf79`.
- PR 9 on 25 used SHA-256 `bf6163628a58b7224c827adacc54a3b521080e7b7f38fd86ade361ace2472326`.
- Depth used SHA-256 `89bddd7e7e4383bdc60962265a178f3103abf44b47f3612d0fc20b0cc8b27fa4`.
- Depth and size used SHA-256 `127f18ca57c7c64d22a6b8e5bfa1492462fd96fde6e67f22fabd758589e7a62b`.
