# Recompilation on Linux against Preview 23

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52846272446) compared each build directly with the [published Preview 23 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.23). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 1280 × 900 CSS pixel window with Mesa software graphics at scale 1.

All 32 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 18,560 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 23 | J · PR 9 on 23 | D · Depth | S · Depth and size |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RJSD | 7.77233 | 7.82303 | 8.10738 | 8.13174 |
| 2 | JDRS | 7.83114 | 8.04638 | 7.79993 | 8.11269 |
| 3 | DSJR | 7.88207 | 8.04100 | 7.97874 | 7.95433 |
| 4 | SRDJ | 7.85461 | 7.76935 | 7.82678 | 7.85900 |
| 5 | RSJD | 7.66126 | 7.59800 | 7.92857 | 7.78622 |
| 6 | SDRJ | 7.56663 | 7.49015 | 7.57743 | 7.92028 |
| 7 | DJSR | 7.34243 | 7.53733 | 7.58573 | 7.60104 |
| 8 | JRDS | 7.77940 | 7.65200 | 7.87511 | 7.92934 |
| Median |  | 7.77587 | 7.71068 | 7.85094 | 7.92481 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| PR 9 on 23 vs Preview 23 | +0.42% | -1.08% to +1.95% | 4/8 | +0.34% | +0.44% |
| Depth vs Preview 23 | +1.61% | +0.07% to +3.16% | 6/8 | +1.54% | +1.62% |
| Depth and size vs Preview 23 | +2.61% | +1.17% to +4.06% | 8/8 | +1.46% | +2.82% |
| Depth vs PR 9 on 23 | +1.18% | -0.85% to +3.24% | 6/8 | +1.20% | +1.17% |
| Depth and size vs PR 9 on 23 | +2.17% | +0.37% to +4.01% | 7/8 | +1.11% | +2.37% |
| Depth and size vs Depth | +0.98% | -0.79% to +2.79% | 6/8 | -0.09% | +1.18% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 23 | PR 9 on 23 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 173.818 | 170.611 | 171.469 | 171.144 |
| Cold pricing call | 5.705 | 5.735 | 6.240 | 6.210 |
| Warmed calls | 38.100 | 33.210 | 33.195 | 33.460 |
| Report load | 87.653 | 87.283 | 88.237 | 85.466 |
| Aggregation | 23.625 | 24.035 | 23.420 | 23.600 |

All 256 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 23 vs Preview 23 | Pricing load | -3.06% | -5.81% to -0.24% | 23/40 |
| PR 9 on 23 vs Preview 23 | Cold pricing call | +2.74% | -3.01% to +8.84% | 19/40 |
| PR 9 on 23 vs Preview 23 | Warmed calls | -13.22% | -16.59% to -9.72% | 36/40 |
| PR 9 on 23 vs Preview 23 | Report load | +1.39% | -3.83% to +6.90% | 11/24 |
| PR 9 on 23 vs Preview 23 | Aggregation | +0.47% | -7.00% to +8.55% | 10/24 |
| Depth vs Preview 23 | Pricing load | -2.48% | -5.58% to +0.72% | 28/40 |
| Depth vs Preview 23 | Cold pricing call | +6.61% | -0.79% to +14.56% | 16/40 |
| Depth vs Preview 23 | Warmed calls | -10.69% | -16.06% to -4.97% | 36/40 |
| Depth vs Preview 23 | Report load | +0.73% | -2.14% to +3.67% | 12/24 |
| Depth vs Preview 23 | Aggregation | -3.01% | -8.84% to +3.19% | 12/24 |
| Depth and size vs Preview 23 | Pricing load | -2.87% | -5.69% to +0.04% | 27/40 |
| Depth and size vs Preview 23 | Cold pricing call | +4.99% | -0.49% to +10.77% | 14/40 |
| Depth and size vs Preview 23 | Warmed calls | -12.37% | -16.00% to -8.58% | 36/40 |
| Depth and size vs Preview 23 | Report load | -2.97% | -6.35% to +0.54% | 15/24 |
| Depth and size vs Preview 23 | Aggregation | -2.88% | -8.51% to +3.10% | 13/24 |
| Depth vs PR 9 on 23 | Pricing load | +0.60% | -1.82% to +3.08% | 19/40 |
| Depth vs PR 9 on 23 | Cold pricing call | +3.76% | -3.57% to +11.65% | 16/40 |
| Depth vs PR 9 on 23 | Warmed calls | +2.92% | -2.70% to +8.87% | 16/40 |
| Depth vs PR 9 on 23 | Report load | -0.66% | -4.01% to +2.80% | 12/24 |
| Depth vs PR 9 on 23 | Aggregation | -3.47% | -7.75% to +1.01% | 17/24 |
| Depth and size vs PR 9 on 23 | Pricing load | +0.20% | -1.55% to +1.98% | 16/40 |
| Depth and size vs PR 9 on 23 | Cold pricing call | +2.18% | -4.02% to +8.79% | 18/40 |
| Depth and size vs PR 9 on 23 | Warmed calls | +0.99% | -3.58% to +5.78% | 16/40 |
| Depth and size vs PR 9 on 23 | Report load | -4.30% | -8.32% to -0.11% | 15/24 |
| Depth and size vs PR 9 on 23 | Aggregation | -3.34% | -7.52% to +1.04% | 13/24 |
| Depth and size vs Depth | Pricing load | -0.40% | -3.32% to +2.62% | 20/40 |
| Depth and size vs Depth | Cold pricing call | -1.52% | -8.10% to +5.54% | 19/40 |
| Depth and size vs Depth | Warmed calls | -1.88% | -7.32% to +3.88% | 17/40 |
| Depth and size vs Depth | Report load | -3.67% | -7.47% to +0.30% | 16/24 |
| Depth and size vs Depth | Aggregation | +0.14% | -2.40% to +2.74% | 12/24 |

The original GitHub summary printed a fixed denominator of six for wins. This table counts all eight rounds from their raw records. The displayed Speedometer scores were unaffected.

## Suite medians in milliseconds

| Suite | Preview 23 | PR 9 on 23 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 130.305 | 131.135 | 132.365 | 132.480 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 129.310 | 129.370 | 128.570 | 128.000 |
| TodoMVC-WebComponents | 43.075 | 42.420 | 42.520 | 42.590 |
| TodoMVC-React-Complex-DOM | 164.050 | 166.525 | 159.515 | 143.885 |
| TodoMVC-React-Redux | 191.315 | 187.345 | 186.950 | 163.595 |
| TodoMVC-Backbone | 99.885 | 100.955 | 98.605 | 98.580 |
| TodoMVC-Angular-Complex-DOM | 160.525 | 159.830 | 157.460 | 154.640 |
| TodoMVC-Vue | 78.410 | 79.570 | 78.375 | 79.095 |
| TodoMVC-jQuery | 464.330 | 471.845 | 462.295 | 460.285 |
| TodoMVC-Preact-Complex-DOM | 45.355 | 44.425 | 43.825 | 45.020 |
| TodoMVC-Svelte-Complex-DOM | 39.025 | 40.000 | 38.360 | 38.675 |
| TodoMVC-Lit-Complex-DOM | 51.210 | 52.630 | 52.070 | 51.005 |
| NewsSite-Next | 254.575 | 249.820 | 250.385 | 245.705 |
| NewsSite-Nuxt | 203.810 | 202.125 | 200.865 | 192.885 |
| Editor-CodeMirror | 58.545 | 55.285 | 56.265 | 55.775 |
| Editor-TipTap | 199.695 | 200.825 | 196.050 | 195.480 |
| Charts-observable-plot | 165.850 | 166.410 | 165.280 | 166.810 |
| Charts-chartjs | 147.230 | 143.410 | 142.800 | 139.920 |
| React-Stockcharts-SVG | 319.800 | 326.775 | 313.085 | 306.345 |
| Perf-Dashboard | 162.000 | 159.995 | 159.160 | 159.320 |

## Input checks

The tested builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The Linux captures use JPEG and may conceal small pixel differences.

[Session CSV](linux-tier23.csv) · [Page timings](linux-tier23-pages.csv)

- Preview 23 used SHA-256 `bd904f75ba31c6380b5aa270880f0f6297a175bd2b7da692442d82d80c74d3d2`.
- PR 9 on 23 used SHA-256 `1b9ae5bc080047e227d0e4db5e06a40067706e55e687ee732f6ebe78bc1fddde`.
- Depth used SHA-256 `426e197065da023ecb3cbf968a127845bd98c264c6edde2755589e505c3c9663`.
- Depth and size used SHA-256 `fc56f97663e3c4cd4120f7b95967bb9e35838dd435ccd20284baa343e57be08c`.
