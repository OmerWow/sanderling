# Packed property tags on Preview 23

Preview 14 scored 5.065 and PR 9 on Preview 23 scored 5.378. Four-bit tags scored 5.421, a paired change of +0.98% against A. Six-bit tags scored 5.426 (+0.94% against A). The target is 30.

[GitHub run](https://github.com/sanderlingbrowser/sanderling/actions/runs/52814670760) · [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) · [Session scores](speedometer-23.csv)

The GitHub Windows Server 2022 VM used 4 logical processors on AMD EPYC 9V74 80-Core Processor. Each session used a fresh process and profile, a visible 850 × 650 CSS viewport and scale 1. Each executable took each position once across the four orders PACB, ABPC, BCAP, CPBA. The scores were independently reconstructed from all 160 iterations and 9,280 actions.

A is the PR on Preview 23. B stores four bits per property for shapes of up to eight properties. C spreads each tag across six bits of a byte. Both compare candidate names in the original order with full string equality before returning the slot. The old indexed lookup still handles larger shapes. The idea for the tag check came from [Abseil’s Swiss tables](https://abseil.io/about/design/swisstables).

The three source builds passed the JavaScript and DOM fixtures. Their DOM states, 39 geometry and style records and JPEG captures matched. JPEG compression can hide pixel differences. The Rust version matched across the three builds. All Preview 23 builds had identical dependency locks.

| Browser | Round 1 | Round 2 | Round 3 | Round 4 | Median |
| --- | ---: | ---: | ---: | ---: | ---: |
| P · Preview 14 | 5.066 | 5.069 | 5.015 | 5.064 | 5.065 |
| A · PR 9 on Preview 23 | 5.376 | 5.381 | 5.336 | 5.402 | 5.378 |
| B · Four-bit tags | 5.390 | 5.473 | 5.438 | 5.404 | 5.421 |
| C · Six-bit tags | 5.415 | 5.396 | 5.449 | 5.438 | 5.426 |

Changes are geometric means of within-round score ratios. Positive values are faster. Intervals use paired log ratios with three degrees of freedom. Four pairs give limited precision.

| Comparison | Paired change | Approx. 95% interval | Wins |
| --- | ---: | ---: | ---: |
| PR 9 on Preview 23 vs Preview 14 | +6.34% | +5.93% to +6.74% | 4/4 |
| Four-bit tags vs Preview 14 | +7.37% | +5.82% to +8.95% | 4/4 |
| Six-bit tags vs Preview 14 | +7.34% | +5.83% to +8.87% | 4/4 |
| Four-bit tags vs PR 9 on Preview 23 | +0.98% | -0.55% to +2.52% | 4/4 |
| Six-bit tags vs Four-bit tags | -0.03% | -1.51% to +1.47% | 3/4 |
| Six-bit tags vs PR 9 on Preview 23 | +0.94% | -0.33% to +2.23% | 4/4 |

## Median suite time in milliseconds

Each entry is the median of 40 per-iteration times. The ratio uses B time divided by C time. Values above one favor C. The suite medians are for diagnosis. The benchmark score uses every iteration.

| Suite | P | A | B | C | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| TodoMVC-Preact-Complex-DOM | 69.12 | 68.75 | 69.42 | 66.67 | 1.04× |
| Charts-chartjs | 258.05 | 227.93 | 229.41 | 221.98 | 1.03× |
| TodoMVC-Backbone | 146.97 | 137.15 | 139.12 | 136.42 | 1.02× |
| TodoMVC-React-Complex-DOM | 231.51 | 218.83 | 218.07 | 214.81 | 1.02× |
| TodoMVC-Angular-Complex-DOM | 226.34 | 213.95 | 211.77 | 208.75 | 1.01× |
| React-Stockcharts-SVG | 450.08 | 431.54 | 429.38 | 423.43 | 1.01× |
| TodoMVC-JavaScript-ES5 | 210.81 | 202.87 | 200.07 | 197.48 | 1.01× |
| NewsSite-Next | 351.90 | 327.56 | 326.40 | 323.39 | 1.01× |
| TodoMVC-Svelte-Complex-DOM | 54.92 | 52.68 | 52.12 | 51.68 | 1.01× |
| Editor-CodeMirror | 92.91 | 88.86 | 86.27 | 85.86 | 1.00× |
| TodoMVC-Vue | 123.61 | 117.60 | 117.46 | 117.22 | 1.00× |
| TodoMVC-jQuery | 750.71 | 676.85 | 681.26 | 681.36 | 1.00× |
| NewsSite-Nuxt | 291.67 | 277.59 | 275.95 | 276.27 | 1.00× |
| TodoMVC-Lit-Complex-DOM | 80.37 | 79.09 | 77.12 | 77.38 | 1.00× |
| Perf-Dashboard | 237.34 | 228.91 | 229.44 | 230.42 | 1.00× |
| Charts-observable-plot | 267.87 | 228.08 | 225.54 | 226.89 | 0.99× |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 211.32 | 192.52 | 190.20 | 191.61 | 0.99× |
| Editor-TipTap | 252.84 | 250.35 | 246.28 | 248.56 | 0.99× |
| TodoMVC-React-Redux | 256.95 | 248.35 | 243.80 | 246.11 | 0.99× |
| TodoMVC-WebComponents | 71.39 | 68.06 | 65.98 | 68.48 | 0.96× |

## Page checks

192 separate navigations returned the expected values. Medians are milliseconds. Negative changes indicate less time. Each comparison uses paired time ratios. Intervals use log ratios averaged within each randomized order and its reverse.

| Workload | Preview 11 | Preview 14 | A | B | C | C vs 11 | C vs 14 | C vs A | C vs B | 95% vs B | Wins vs B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 476.875 | 472.082 | 229.606 | 229.089 | 230.552 | -47.50% | -47.71% | +8.03% | +3.12% | -8.75% to +16.54% | 11/20 |
| Cold call | 8.105 | 8.125 | 7.705 | 7.585 | 7.605 | -6.07% | -6.16% | +0.35% | +0.89% | -5.29% to +7.47% | 10/20 |
| Warmed calls | 56.990 | 57.270 | 45.765 | 46.380 | 46.585 | -18.86% | -19.34% | +4.30% | +0.77% | -1.30% to +2.89% | 10/20 |
| Report load | 192.768 | 188.132 | 120.039 | 116.473 | 115.367 | -31.77% | -26.84% | -1.00% | +1.50% | -9.65% to +14.04% | 7/12 |
| Aggregation | 48.425 | 47.385 | 39.360 | 37.775 | 37.830 | -21.65% | -20.82% | -3.39% | +0.38% | -3.56% to +4.48% | 7/12 |

The earlier PR checkpoint is [e5b858e](https://github.com/sanderlingbrowser/sanderling/commit/e5b858e531eacdebbbcdaa0f8498678c46701aad). The table compares both variants with build A, then build C with that earlier checkpoint.

| Workload | Earlier PR ms | B vs A | 95% | Wins | C vs A | 95% | Wins | C vs earlier PR | 95% | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 291.621 | +4.76% | -1.41% to +11.32% | 9/20 | +8.03% | -1.57% to +18.57% | 6/20 | -9.67% | -23.10% to +6.12% | 15/20 |
| Cold call | 8.030 | -0.53% | -8.31% to +7.91% | 15/20 | +0.35% | -5.67% to +6.76% | 13/20 | -3.42% | -10.46% to +4.16% | 17/20 |
| Warmed calls | 45.235 | +3.51% | -2.55% to +9.94% | 6/20 | +4.30% | -1.96% to +10.97% | 5/20 | +6.03% | -2.27% to +15.04% | 8/20 |
| Report load | 124.062 | -2.46% | -13.73% to +10.28% | 7/12 | -1.00% | -18.36% to +20.06% | 9/12 | -7.69% | -18.87% to +5.03% | 10/12 |
| Aggregation | 38.325 | -3.76% | -7.55% to +0.20% | 7/12 | -3.39% | -6.57% to -0.10% | 7/12 | -3.52% | -10.34% to +3.83% | 7/12 |

## Build checks

The warning counts come from the compiler logs for the measured executables. Each number counts messages, which can include multiple messages per function. These jobs recorded the executable digests without uncompressed sizes.

| Build log | Bytes | Control flow changes | Inconsistent counter counts |
| --- | ---: | ---: | ---: |
| [PR 9 on Preview 23](https://github.com/sanderlingbrowser/sanderling/actions/runs/52806430213/job/163456757242) | — | 3,773 | 220 |
| [Four-bit tags](https://github.com/sanderlingbrowser/sanderling/actions/runs/52808902154/job/163465252637) | — | 3,776 | 220 |
| [Six-bit tags](https://github.com/sanderlingbrowser/sanderling/actions/runs/52808902154/job/163465253349) | — | 3,776 | 220 |

The three builds matched on all 1,657,500 RGB pixel positions in three frames of a mixed image scene. All 508 image rectangles, center colors and hit targets matched their expected values. The scene changes fills, removes elements and inserts both bitmaps and inline SVGs. The same builds passed the separate JavaScript, DOM, geometry and screenshot checks. These results cover the fixed fixtures on this VM.

## Executables

- [Preview 14](https://github.com/sanderlingbrowser/sanderling/tree/v0.1.0-preview.14) used SHA-256 `b7cdde0c0620241cae42b003c1e332098d83806e7519216de7b7c16dd5482b80`.
- [PR 9 on Preview 23](https://github.com/sanderlingbrowser/sanderling/tree/f4be6d136c8759e46077047a65c9ca80095279c8) used SHA-256 `28796b19439f6184bc5020806d799977c37a11cb51044ccea4cbcea7627f925c`.
- [Four-bit tags](https://github.com/sanderlingbrowser/sanderling/tree/99ae0a1a708a0544319ceecc15847a7179400605) used SHA-256 `1fbb3f51f756a4b89f5a901dbc0a328a678fe61135864ec9d0db036010b451bc`.
- [Six-bit tags](https://github.com/sanderlingbrowser/sanderling/tree/678376be9c309fb2e613e2182031933c812bcca8) used SHA-256 `c101cc5faaee91ddae113eb925369bdfd1cd81d1043d4678ae26aa590d777c0c`.
