# Property lookups on Linux against Preview 23

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52842931817) compared each build directly with the [published Preview 23 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.23). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 1280 × 900 CSS pixel window with Mesa software graphics at scale 1.

All 18 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 10,440 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 23 | J · PR 9 on 23 | T · Six-bit tags |
| ---: | --- | ---: | ---: | ---: |
| 1 | RTJ | 7.56920 | 7.77862 | 7.73460 |
| 2 | JTR | 7.91957 | 7.82470 | 7.63064 |
| 3 | TJR | 7.67745 | 7.74147 | 7.70859 |
| 4 | RJT | 7.67981 | 7.75757 | 7.89095 |
| 5 | JRT | 7.96825 | 8.14073 | 8.02833 |
| 6 | TRJ | 8.15331 | 8.08462 | 8.05717 |
| Median |  | 7.79969 | 7.80166 | 7.81278 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| PR 9 on 23 vs Preview 23 | +0.78% | -0.87% to +2.45% | 4/6 | +1.24% | +0.69% |
| Six-bit tags vs Preview 23 | +0.19% | -2.26% to +2.70% | 4/6 | -0.82% | +0.37% |
| Six-bit tags vs PR 9 on 23 | -0.59% | -2.03% to +0.88% | 1/6 | -2.04% | -0.32% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 23 | PR 9 on 23 | Six-bit tags |
| --- | ---: | ---: | ---: |
| Pricing load | 175.260 | 169.658 | 171.478 |
| Cold pricing call | 5.855 | 5.950 | 5.910 |
| Warmed calls | 38.030 | 33.100 | 33.515 |
| Report load | 87.106 | 88.084 | 90.338 |
| Aggregation | 23.780 | 23.970 | 23.995 |

All 192 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 23 vs Preview 23 | Pricing load | -5.37% | -7.86% to -2.81% | 33/40 |
| PR 9 on 23 vs Preview 23 | Cold pricing call | -0.26% | -6.38% to +6.26% | 22/40 |
| PR 9 on 23 vs Preview 23 | Warmed calls | -15.26% | -17.74% to -12.70% | 38/40 |
| PR 9 on 23 vs Preview 23 | Report load | +0.57% | -3.00% to +4.27% | 13/24 |
| PR 9 on 23 vs Preview 23 | Aggregation | +3.61% | -2.39% to +9.98% | 10/24 |
| Six-bit tags vs Preview 23 | Pricing load | -3.96% | -6.39% to -1.47% | 27/40 |
| Six-bit tags vs Preview 23 | Cold pricing call | -0.21% | -5.78% to +5.70% | 20/40 |
| Six-bit tags vs Preview 23 | Warmed calls | -13.85% | -16.07% to -11.56% | 39/40 |
| Six-bit tags vs Preview 23 | Report load | +3.20% | -0.38% to +6.92% | 7/24 |
| Six-bit tags vs Preview 23 | Aggregation | +2.89% | -3.45% to +9.66% | 10/24 |
| Six-bit tags vs PR 9 on 23 | Pricing load | +1.49% | +0.16% to +2.84% | 14/40 |
| Six-bit tags vs PR 9 on 23 | Cold pricing call | +0.05% | -6.05% to +6.56% | 20/40 |
| Six-bit tags vs PR 9 on 23 | Warmed calls | +1.67% | -2.08% to +5.56% | 18/40 |
| Six-bit tags vs PR 9 on 23 | Report load | +2.62% | -0.94% to +6.30% | 7/24 |
| Six-bit tags vs PR 9 on 23 | Aggregation | -0.69% | -7.34% to +6.43% | 13/24 |

## Suite medians in milliseconds

| Suite | Preview 23 | PR 9 on 23 | Six-bit tags |
| --- | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 131.895 | 131.140 | 128.740 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 130.050 | 125.825 | 128.030 |
| TodoMVC-WebComponents | 42.020 | 41.450 | 42.160 |
| TodoMVC-React-Complex-DOM | 167.660 | 164.535 | 169.910 |
| TodoMVC-React-Redux | 185.695 | 185.140 | 189.055 |
| TodoMVC-Backbone | 97.645 | 97.580 | 98.285 |
| TodoMVC-Angular-Complex-DOM | 159.790 | 157.770 | 157.400 |
| TodoMVC-Vue | 76.880 | 77.380 | 76.850 |
| TodoMVC-jQuery | 462.285 | 464.140 | 462.850 |
| TodoMVC-Preact-Complex-DOM | 43.260 | 43.135 | 43.725 |
| TodoMVC-Svelte-Complex-DOM | 37.590 | 36.655 | 37.160 |
| TodoMVC-Lit-Complex-DOM | 48.990 | 47.635 | 48.500 |
| NewsSite-Next | 250.340 | 249.340 | 248.045 |
| NewsSite-Nuxt | 197.330 | 197.600 | 195.305 |
| Editor-CodeMirror | 54.285 | 55.705 | 55.565 |
| Editor-TipTap | 199.040 | 196.410 | 197.360 |
| Charts-observable-plot | 167.190 | 166.300 | 169.510 |
| Charts-chartjs | 141.255 | 142.590 | 143.480 |
| React-Stockcharts-SVG | 317.925 | 318.760 | 313.580 |
| Perf-Dashboard | 160.800 | 158.430 | 163.825 |

## Input checks

The tested builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The Linux captures use JPEG and may conceal small pixel differences.

[Session CSV](linux-release23.csv) · [Page timings](linux-release23-pages.csv)

- Preview 23 used SHA-256 `bd904f75ba31c6380b5aa270880f0f6297a175bd2b7da692442d82d80c74d3d2`.
- PR 9 on 23 used SHA-256 `1b9ae5bc080047e227d0e4db5e06a40067706e55e687ee732f6ebe78bc1fddde`.
- Six-bit tags used SHA-256 `fc5f1ae400b591d4bb86db3fb5b1d5209d1f1e42fc08197cc14116048585f62d`.
