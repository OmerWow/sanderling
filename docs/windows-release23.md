# Property lookups on Windows against Preview 23

The [GitHub job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52843069765) compared each build directly with the [published Preview 23 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.23). All builds used the package’s filter lists and extension resources. Each started a fresh process and profile in a visible 850 × 650 CSS pixel window with Mesa software graphics at scale 1.

All 16 sessions ran [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Reconstructing the scores from 9,280 actions matched every reported score. The paired changes use geometric means of within-round ratios. Approximate 95% intervals use paired log ratios. All sessions in this table used one VM.

| Round | Order | R · Preview 23 | A · PR 9 on 22 | B · PR 9 on 23 | C · Six-bit tags |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | RACB | 6.54647 | 6.40259 | 6.21476 | 6.09834 |
| 2 | ABRC | 6.15457 | 6.41806 | 6.16913 | 6.01922 |
| 3 | BCAR | 6.20375 | 6.25235 | 6.07774 | 6.12381 |
| 4 | CRBA | 6.49861 | 6.33324 | 6.30070 | 6.40013 |
| Median |  | 6.35118 | 6.36792 | 6.19195 | 6.11107 |

| Comparison | Paired score | Approx. 95% | Wins | First two iterations | Last eight |
| --- | ---: | ---: | ---: | ---: | ---: |
| PR 9 on 22 vs Preview 23 | +0.04% | -4.85% to +5.18% | 2/4 | -1.24% | +0.28% |
| PR 9 on 23 vs Preview 23 | -2.50% | -5.94% to +1.08% | 1/4 | -2.10% | -2.57% |
| Six-bit tags vs Preview 23 | -2.99% | -7.12% to +1.32% | 0/4 | -5.53% | -2.53% |
| PR 9 on 23 vs PR 9 on 22 | -2.54% | -4.77% to -0.25% | 0/4 | -0.87% | -2.84% |
| Six-bit tags vs PR 9 on 23 | -0.51% | -3.57% to +2.66% | 2/4 | -3.50% | +0.04% |
| Six-bit tags vs PR 9 on 22 | -3.03% | -7.97% to +2.17% | 1/4 | -4.34% | -2.80% |

The iteration splits help diagnose startup effects. The benchmark uses all ten iterations per session.

## Separate navigation times

Negative changes indicate faster completion. The table uses milliseconds. Each process navigated once. Intervals group each randomized order with its reverse.

| Task | Preview 23 | PR 9 on 22 | PR 9 on 23 | Six-bit tags |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 351.868 | 188.188 | 187.967 | 185.536 |
| Cold pricing call | 6.270 | 6.275 | 6.305 | 6.260 |
| Warmed calls | 43.855 | 38.835 | 38.620 | 38.585 |
| Report load | 98.864 | 96.710 | 95.596 | 97.481 |
| Aggregation | 32.040 | 29.665 | 30.835 | 30.265 |

All 256 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 22 vs Preview 23 | Pricing load | -30.48% | -39.13% to -20.60% | 32/40 |
| PR 9 on 22 vs Preview 23 | Cold pricing call | -1.55% | -4.86% to +1.88% | 25/40 |
| PR 9 on 22 vs Preview 23 | Warmed calls | -12.52% | -13.78% to -11.24% | 40/40 |
| PR 9 on 22 vs Preview 23 | Report load | -1.72% | -7.66% to +4.61% | 14/24 |
| PR 9 on 22 vs Preview 23 | Aggregation | -4.93% | -8.26% to -1.49% | 18/24 |
| PR 9 on 23 vs Preview 23 | Pricing load | -31.90% | -40.73% to -21.76% | 33/40 |
| PR 9 on 23 vs Preview 23 | Cold pricing call | +2.80% | -2.34% to +8.22% | 17/40 |
| PR 9 on 23 vs Preview 23 | Warmed calls | -12.13% | -13.34% to -10.90% | 39/40 |
| PR 9 on 23 vs Preview 23 | Report load | -2.32% | -8.53% to +4.31% | 14/24 |
| PR 9 on 23 vs Preview 23 | Aggregation | -2.21% | -6.84% to +2.66% | 13/24 |
| Six-bit tags vs Preview 23 | Pricing load | -32.88% | -41.36% to -23.18% | 32/40 |
| Six-bit tags vs Preview 23 | Cold pricing call | -1.64% | -5.86% to +2.78% | 24/40 |
| Six-bit tags vs Preview 23 | Warmed calls | -12.90% | -14.78% to -10.99% | 39/40 |
| Six-bit tags vs Preview 23 | Report load | -3.32% | -6.90% to +0.40% | 16/24 |
| Six-bit tags vs Preview 23 | Aggregation | -2.67% | -6.45% to +1.26% | 16/24 |
| PR 9 on 23 vs PR 9 on 22 | Pricing load | -2.05% | -7.74% to +3.98% | 23/40 |
| PR 9 on 23 vs PR 9 on 22 | Cold pricing call | +4.42% | -1.36% to +10.53% | 12/40 |
| PR 9 on 23 vs PR 9 on 22 | Warmed calls | +0.45% | -0.93% to +1.84% | 21/40 |
| PR 9 on 23 vs PR 9 on 22 | Report load | -0.62% | -6.50% to +5.63% | 10/24 |
| PR 9 on 23 vs PR 9 on 22 | Aggregation | +2.87% | -0.56% to +6.42% | 8/24 |
| Six-bit tags vs PR 9 on 23 | Pricing load | -1.44% | -9.13% to +6.90% | 17/40 |
| Six-bit tags vs PR 9 on 23 | Cold pricing call | -4.32% | -9.78% to +1.48% | 27/40 |
| Six-bit tags vs PR 9 on 23 | Warmed calls | -0.88% | -3.17% to +1.45% | 23/40 |
| Six-bit tags vs PR 9 on 23 | Report load | -1.02% | -6.21% to +4.46% | 9/24 |
| Six-bit tags vs PR 9 on 23 | Aggregation | -0.47% | -3.97% to +3.15% | 12/24 |
| Six-bit tags vs PR 9 on 22 | Pricing load | -3.46% | -10.60% to +4.25% | 19/40 |
| Six-bit tags vs PR 9 on 22 | Cold pricing call | -0.09% | -3.02% to +2.92% | 24/40 |
| Six-bit tags vs PR 9 on 22 | Warmed calls | -0.44% | -2.24% to +1.39% | 20/40 |
| Six-bit tags vs PR 9 on 22 | Report load | -1.63% | -6.34% to +3.31% | 13/24 |
| Six-bit tags vs PR 9 on 22 | Aggregation | +2.38% | -1.53% to +6.44% | 8/24 |

## Suite medians in milliseconds

| Suite | Preview 23 | PR 9 on 22 | PR 9 on 23 | Six-bit tags |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 170.950 | 165.765 | 172.535 | 174.580 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 165.655 | 164.770 | 170.840 | 168.210 |
| TodoMVC-WebComponents | 57.885 | 57.195 | 58.930 | 59.930 |
| TodoMVC-React-Complex-DOM | 181.590 | 182.890 | 189.655 | 189.905 |
| TodoMVC-React-Redux | 207.100 | 206.870 | 210.815 | 211.005 |
| TodoMVC-Backbone | 119.380 | 116.435 | 119.370 | 120.940 |
| TodoMVC-Angular-Complex-DOM | 177.810 | 180.555 | 183.325 | 185.615 |
| TodoMVC-Vue | 102.185 | 100.805 | 103.500 | 104.440 |
| TodoMVC-jQuery | 569.595 | 572.965 | 584.605 | 593.005 |
| TodoMVC-Preact-Complex-DOM | 54.580 | 57.395 | 57.350 | 57.495 |
| TodoMVC-Svelte-Complex-DOM | 46.810 | 47.890 | 47.550 | 49.165 |
| TodoMVC-Lit-Complex-DOM | 67.680 | 67.920 | 69.960 | 69.725 |
| NewsSite-Next | 275.995 | 274.260 | 286.590 | 285.205 |
| NewsSite-Nuxt | 235.880 | 231.320 | 242.150 | 241.585 |
| Editor-CodeMirror | 76.245 | 75.415 | 75.165 | 76.060 |
| Editor-TipTap | 217.620 | 208.670 | 218.370 | 221.975 |
| Charts-observable-plot | 195.830 | 190.230 | 197.400 | 199.850 |
| Charts-chartjs | 194.750 | 192.270 | 197.265 | 194.110 |
| React-Stockcharts-SVG | 389.060 | 373.820 | 384.065 | 388.155 |
| Perf-Dashboard | 192.780 | 193.980 | 199.890 | 200.310 |

## Input checks

The three source builds passed the JS and DOM fixtures. The fragment geometry, DOM state and JPEG capture matched. All three mixed-image frames matched across the same builds, with 508 expected rectangles and hit targets. The mixed-image comparisons use RGB PNG.

[Session CSV](windows-release23.csv) · [Page timings](windows-release23-pages.csv)

- Preview 23 used SHA-256 `6f2e32a83296f6afaf3416efe859d411d4eba61a464ddf26ca24dbea70b427e7`.
- PR 9 on 22 used SHA-256 `4e2453bf3ff6f1b05edfd7aae9198d0a69f464e35ff79c67875f20cb86271c79`.
- PR 9 on 23 used SHA-256 `28796b19439f6184bc5020806d799977c37a11cb51044ccea4cbcea7627f925c`.
- Six-bit tags used SHA-256 `c101cc5faaee91ddae113eb925369bdfd1cd81d1043d4678ae26aa590d777c0c`.
