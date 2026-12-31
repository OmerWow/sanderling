# Recompilation on Linux against Preview 24

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52865707631) compared each build directly with the [published Preview 24 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.24). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 1280 × 900 CSS pixel window with Mesa software graphics at scale 1.

All 32 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 18,560 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 24 | J · PR 9 on 24 | D · Depth | S · Depth and size |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RJSD | 5.41886 | 5.40623 | 5.43106 | 5.45568 |
| 2 | JDRS | 5.36137 | 5.29248 | 5.40327 | 5.42527 |
| 3 | DSJR | 5.45915 | 5.45497 | 5.44337 | 5.49542 |
| 4 | SRDJ | 5.34099 | 5.34437 | 5.33596 | 5.41762 |
| 5 | RSJD | 5.33578 | 5.40006 | 5.49020 | 5.55048 |
| 6 | SDRJ | 5.44521 | 5.46437 | 5.44011 | 5.55188 |
| 7 | DJSR | 5.51877 | 5.48265 | 5.56139 | 5.55441 |
| 8 | JRDS | 5.46303 | 5.49020 | 5.49537 | 5.60471 |
| Median |  | 5.43203 | 5.43060 | 5.44174 | 5.52295 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| PR 9 on 24 vs Preview 24 | -0.02% | -0.65% to +0.61% | 4/8 | +1.03% | -0.21% |
| Depth vs Preview 24 | +0.59% | -0.25% to +1.44% | 5/8 | +0.49% | +0.62% |
| Depth and size vs Preview 24 | +1.64% | +0.66% to +2.63% | 8/8 | +0.83% | +1.80% |
| Depth vs PR 9 on 24 | +0.61% | -0.20% to +1.43% | 5/8 | -0.54% | +0.84% |
| Depth and size vs PR 9 on 24 | +1.66% | +1.05% to +2.28% | 8/8 | -0.20% | +2.02% |
| Depth and size vs Depth | +1.04% | +0.39% to +1.70% | 7/8 | +0.34% | +1.17% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 24 | PR 9 on 24 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 259.417 | 253.854 | 256.187 | 255.146 |
| Cold pricing call | 8.615 | 8.665 | 8.950 | 8.960 |
| Warmed calls | 57.510 | 49.625 | 49.505 | 49.295 |
| Report load | 125.783 | 124.258 | 123.192 | 125.635 |
| Aggregation | 35.645 | 35.810 | 35.285 | 35.080 |

All 384 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 24 vs Preview 24 | Pricing load | -3.13% | -4.92% to -1.30% | 44/60 |
| PR 9 on 24 vs Preview 24 | Cold pricing call | +1.94% | -4.99% to +9.38% | 26/60 |
| PR 9 on 24 vs Preview 24 | Warmed calls | -18.29% | -21.56% to -14.88% | 58/60 |
| PR 9 on 24 vs Preview 24 | Report load | -0.06% | -2.97% to +2.92% | 22/36 |
| PR 9 on 24 vs Preview 24 | Aggregation | +0.11% | -4.83% to +5.30% | 21/36 |
| Depth vs Preview 24 | Pricing load | -2.42% | -4.35% to -0.45% | 39/60 |
| Depth vs Preview 24 | Cold pricing call | +6.21% | -0.46% to +13.33% | 20/60 |
| Depth vs Preview 24 | Warmed calls | -17.83% | -20.37% to -15.21% | 59/60 |
| Depth vs Preview 24 | Report load | +0.58% | -1.75% to +2.95% | 20/36 |
| Depth vs Preview 24 | Aggregation | +3.59% | -1.67% to +9.12% | 18/36 |
| Depth and size vs Preview 24 | Pricing load | -2.64% | -4.46% to -0.78% | 44/60 |
| Depth and size vs Preview 24 | Cold pricing call | +5.57% | +1.39% to +9.91% | 23/60 |
| Depth and size vs Preview 24 | Warmed calls | -18.13% | -20.65% to -15.54% | 58/60 |
| Depth and size vs Preview 24 | Report load | +0.55% | -2.69% to +3.90% | 19/36 |
| Depth and size vs Preview 24 | Aggregation | +0.28% | -4.57% to +5.39% | 17/36 |
| Depth vs PR 9 on 24 | Pricing load | +0.73% | -0.63% to +2.12% | 25/60 |
| Depth vs PR 9 on 24 | Cold pricing call | +4.19% | -1.65% to +10.37% | 23/60 |
| Depth vs PR 9 on 24 | Warmed calls | +0.57% | -3.66% to +4.98% | 31/60 |
| Depth vs PR 9 on 24 | Report load | +0.64% | -1.80% to +3.14% | 18/36 |
| Depth vs PR 9 on 24 | Aggregation | +3.47% | -0.77% to +7.90% | 15/36 |
| Depth and size vs PR 9 on 24 | Pricing load | +0.51% | -0.94% to +1.98% | 29/60 |
| Depth and size vs PR 9 on 24 | Cold pricing call | +3.56% | -3.44% to +11.05% | 24/60 |
| Depth and size vs PR 9 on 24 | Warmed calls | +0.19% | -3.85% to +4.41% | 36/60 |
| Depth and size vs PR 9 on 24 | Report load | +0.62% | -2.75% to +4.10% | 18/36 |
| Depth and size vs PR 9 on 24 | Aggregation | +0.18% | -4.96% to +5.59% | 22/36 |
| Depth and size vs Depth | Pricing load | -0.22% | -1.84% to +1.42% | 34/60 |
| Depth and size vs Depth | Cold pricing call | -0.61% | -6.44% to +5.59% | 32/60 |
| Depth and size vs Depth | Warmed calls | -0.37% | -4.27% to +3.68% | 35/60 |
| Depth and size vs Depth | Report load | -0.02% | -3.49% to +3.57% | 16/36 |
| Depth and size vs Depth | Aggregation | -3.19% | -8.23% to +2.13% | 20/36 |

## Suite medians in milliseconds

| Suite | Preview 24 | PR 9 on 24 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 193.080 | 191.775 | 190.400 | 193.610 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 181.525 | 180.490 | 179.830 | 180.495 |
| TodoMVC-WebComponents | 69.520 | 69.745 | 69.200 | 69.270 |
| TodoMVC-React-Complex-DOM | 230.190 | 235.265 | 220.120 | 208.140 |
| TodoMVC-React-Redux | 262.460 | 259.670 | 260.930 | 230.950 |
| TodoMVC-Backbone | 142.425 | 142.595 | 143.095 | 142.130 |
| TodoMVC-Angular-Complex-DOM | 221.435 | 219.705 | 218.070 | 222.125 |
| TodoMVC-Vue | 122.380 | 121.280 | 122.900 | 122.340 |
| TodoMVC-jQuery | 626.485 | 627.770 | 629.295 | 623.595 |
| TodoMVC-Preact-Complex-DOM | 65.800 | 65.610 | 66.080 | 66.220 |
| TodoMVC-Svelte-Complex-DOM | 54.210 | 54.315 | 53.470 | 54.400 |
| TodoMVC-Lit-Complex-DOM | 76.600 | 77.540 | 76.305 | 77.535 |
| NewsSite-Next | 317.790 | 322.130 | 320.240 | 321.340 |
| NewsSite-Nuxt | 276.470 | 277.315 | 279.880 | 268.315 |
| Editor-CodeMirror | 81.975 | 83.405 | 84.660 | 77.300 |
| Editor-TipTap | 255.845 | 258.555 | 258.385 | 257.130 |
| Charts-observable-plot | 238.145 | 236.845 | 237.170 | 238.035 |
| Charts-chartjs | 224.630 | 218.130 | 215.315 | 217.795 |
| React-Stockcharts-SVG | 448.310 | 451.070 | 453.010 | 427.340 |
| Perf-Dashboard | 227.670 | 226.500 | 227.250 | 228.045 |

## Input checks

All four builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The Linux captures use JPEG and may conceal small pixel differences.

[Session CSV](linux-tier24.csv) · [Page timings](linux-tier24-pages.csv)

- Preview 24 used SHA-256 `0075eba9ff85c0012e62ac9beb8681572b3117753a62925dc4ef1168f08da332`.
- PR 9 on 24 used SHA-256 `634fdfb7688b75accf13c90cc8a7319527a84898c401d87c70e776b1d561a832`.
- Depth used SHA-256 `67273caf2728ad990603b4397ff4248619b4c845507ff3b5171cd565081d95a1`.
- Depth and size used SHA-256 `19ad59685d88f895ea02acd74ca1afe6a1bcb08bd2563d9739f80e2f8555a3bb`.
