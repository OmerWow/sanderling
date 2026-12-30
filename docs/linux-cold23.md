# Cold branch coverage on Linux against Preview 23

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52847937717) compared each build directly with the [published Preview 23 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.23). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 1280 × 900 CSS pixel window with Mesa software graphics at scale 1.

All 32 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 18,560 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 23 | J · PR 9 on 23 | L · Later compile | H · Also shared |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RJHL | 7.60582 | 7.45123 | 7.73154 | 7.36729 |
| 2 | JLRH | 7.88467 | 8.00776 | 7.86325 | 7.97704 |
| 3 | LHJR | 8.05853 | 8.13795 | 7.84502 | 7.86921 |
| 4 | HRLJ | 8.03271 | 7.84578 | 8.00117 | 8.10636 |
| 5 | RHJL | 7.89303 | 7.94686 | 8.05403 | 7.94068 |
| 6 | HLRJ | 8.03634 | 7.99235 | 8.16634 | 8.25147 |
| 7 | LJHR | 7.87796 | 8.03993 | 8.16762 | 8.05807 |
| 8 | JRLH | 8.02854 | 8.12227 | 7.95290 | 7.92587 |
| Median |  | 7.96079 | 8.00005 | 7.97703 | 7.95886 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| PR 9 on 23 vs Preview 23 | +0.18% | -1.19% to +1.57% | 5/8 | +0.28% | +0.16% |
| Later compile vs Preview 23 | +0.57% | -1.10% to +2.27% | 4/8 | +0.59% | +0.56% |
| Also shared vs Preview 23 | +0.09% | -1.68% to +1.90% | 5/8 | +0.35% | +0.04% |
| Later compile vs PR 9 on 23 | +0.39% | -1.75% to +2.58% | 5/8 | +0.31% | +0.40% |
| Also shared vs PR 9 on 23 | -0.09% | -2.06% to +1.92% | 3/8 | +0.07% | -0.12% |
| Also shared vs Later compile | -0.48% | -2.20% to +1.27% | 4/8 | -0.24% | -0.52% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 23 | PR 9 on 23 | Later compile | Also shared |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 175.395 | 170.624 | 173.029 | 172.389 |
| Cold pricing call | 5.780 | 5.965 | 5.745 | 6.185 |
| Warmed calls | 38.085 | 32.950 | 33.350 | 33.100 |
| Report load | 87.768 | 89.633 | 90.739 | 88.397 |
| Aggregation | 23.600 | 24.235 | 24.435 | 23.645 |

All 256 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 23 vs Preview 23 | Pricing load | -2.62% | -6.31% to +1.22% | 29/40 |
| PR 9 on 23 vs Preview 23 | Cold pricing call | +2.15% | -4.10% to +8.81% | 16/40 |
| PR 9 on 23 vs Preview 23 | Warmed calls | -14.26% | -18.44% to -9.87% | 37/40 |
| PR 9 on 23 vs Preview 23 | Report load | +2.41% | -1.68% to +6.68% | 9/24 |
| PR 9 on 23 vs Preview 23 | Aggregation | +0.00% | -4.15% to +4.34% | 10/24 |
| Later compile vs Preview 23 | Pricing load | -2.42% | -5.82% to +1.11% | 26/40 |
| Later compile vs Preview 23 | Cold pricing call | -2.30% | -7.35% to +3.02% | 19/40 |
| Later compile vs Preview 23 | Warmed calls | -12.01% | -15.82% to -8.04% | 36/40 |
| Later compile vs Preview 23 | Report load | +2.57% | -1.61% to +6.93% | 9/24 |
| Later compile vs Preview 23 | Aggregation | +3.35% | -0.58% to +7.44% | 10/24 |
| Also shared vs Preview 23 | Pricing load | -1.89% | -5.73% to +2.11% | 24/40 |
| Also shared vs Preview 23 | Cold pricing call | +2.66% | -4.77% to +10.67% | 21/40 |
| Also shared vs Preview 23 | Warmed calls | -15.09% | -20.22% to -9.64% | 34/40 |
| Also shared vs Preview 23 | Report load | -0.84% | -4.28% to +2.73% | 12/24 |
| Also shared vs Preview 23 | Aggregation | -1.19% | -6.92% to +4.89% | 13/24 |
| Later compile vs PR 9 on 23 | Pricing load | +0.21% | -2.17% to +2.64% | 17/40 |
| Later compile vs PR 9 on 23 | Cold pricing call | -4.36% | -11.23% to +3.05% | 21/40 |
| Later compile vs PR 9 on 23 | Warmed calls | +2.62% | -1.94% to +7.39% | 15/40 |
| Later compile vs PR 9 on 23 | Report load | +0.15% | -1.54% to +1.87% | 13/24 |
| Later compile vs PR 9 on 23 | Aggregation | +3.35% | -0.52% to +7.37% | 11/24 |
| Also shared vs PR 9 on 23 | Pricing load | +0.75% | -3.14% to +4.78% | 21/40 |
| Also shared vs PR 9 on 23 | Cold pricing call | +0.50% | -6.40% to +7.91% | 17/40 |
| Also shared vs PR 9 on 23 | Warmed calls | -0.97% | -5.97% to +4.29% | 22/40 |
| Also shared vs PR 9 on 23 | Report load | -3.18% | -7.22% to +1.04% | 14/24 |
| Also shared vs PR 9 on 23 | Aggregation | -1.20% | -4.17% to +1.87% | 14/24 |
| Also shared vs Later compile | Pricing load | +0.54% | -2.67% to +3.86% | 25/40 |
| Also shared vs Later compile | Cold pricing call | +5.08% | -2.35% to +13.07% | 20/40 |
| Also shared vs Later compile | Warmed calls | -3.50% | -8.97% to +2.30% | 26/40 |
| Also shared vs Later compile | Report load | -3.32% | -7.98% to +1.57% | 15/24 |
| Also shared vs Later compile | Aggregation | -4.40% | -9.58% to +1.07% | 15/24 |

## Suite medians in milliseconds

| Suite | Preview 23 | PR 9 on 23 | Later compile | Also shared |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 129.480 | 127.605 | 131.165 | 130.545 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 124.790 | 125.510 | 127.340 | 127.040 |
| TodoMVC-WebComponents | 41.285 | 41.365 | 41.475 | 41.465 |
| TodoMVC-React-Complex-DOM | 163.585 | 161.650 | 165.480 | 159.110 |
| TodoMVC-React-Redux | 189.965 | 183.640 | 182.685 | 184.280 |
| TodoMVC-Backbone | 96.710 | 95.545 | 94.960 | 93.790 |
| TodoMVC-Angular-Complex-DOM | 153.240 | 155.470 | 155.215 | 161.690 |
| TodoMVC-Vue | 76.990 | 77.060 | 76.370 | 74.570 |
| TodoMVC-jQuery | 459.605 | 458.100 | 462.325 | 461.800 |
| TodoMVC-Preact-Complex-DOM | 43.985 | 44.085 | 43.235 | 43.375 |
| TodoMVC-Svelte-Complex-DOM | 37.610 | 37.765 | 36.760 | 36.415 |
| TodoMVC-Lit-Complex-DOM | 49.225 | 48.150 | 48.105 | 49.465 |
| NewsSite-Next | 245.990 | 243.165 | 244.735 | 248.615 |
| NewsSite-Nuxt | 198.025 | 197.455 | 193.190 | 190.615 |
| Editor-CodeMirror | 52.275 | 51.330 | 51.850 | 54.890 |
| Editor-TipTap | 194.420 | 196.615 | 196.445 | 194.980 |
| Charts-observable-plot | 167.630 | 163.500 | 165.065 | 164.755 |
| Charts-chartjs | 140.755 | 140.640 | 142.930 | 144.285 |
| React-Stockcharts-SVG | 313.300 | 316.405 | 306.255 | 312.045 |
| Perf-Dashboard | 159.705 | 158.080 | 156.340 | 157.130 |

## Input checks

The tested builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The Linux captures use JPEG and may conceal small pixel differences.

[Session CSV](linux-cold23.csv) · [Page timings](linux-cold23-pages.csv)

- Preview 23 used SHA-256 `bd904f75ba31c6380b5aa270880f0f6297a175bd2b7da692442d82d80c74d3d2`.
- PR 9 on 23 used SHA-256 `1b9ae5bc080047e227d0e4db5e06a40067706e55e687ee732f6ebe78bc1fddde`.
- Later compile used SHA-256 `8f7e17c6dde0f2df00d29e23de1d539a270fac69519779ac5c81c05ed3f25770`.
- Also shared used SHA-256 `97c1bad191eb1902758d981dc12f386eab16d0d272f2d51bd0886d4fd5ee168b`.
