# Six-bit tags compared with the PR before and after Preview 23

Preview 14 scored 4.925 and PR 9 on Preview 22 scored 5.277. PR 9 on Preview 23 scored 5.201, a paired change of -0.48% against A. Six-bit tags scored 5.247 (+0.09% against A). The target is 30.

[GitHub run](https://github.com/sanderlingbrowser/sanderling/actions/runs/52830628401) · [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) · [Session scores](speedometer-23.csv)

The GitHub Windows Server 2022 VM used 4 logical processors on INTEL(R) XEON(R) PLATINUM 8573C. Each session used a fresh process and profile, a visible 850 × 650 CSS viewport and scale 1. Each executable took each position once across the four orders PACB, ABPC, BCAP, CPBA. The scores were independently reconstructed from all 160 iterations and 9,280 actions.

A uses the original PR 9 executable on Preview 22. B merges upstream Preview 23 with the PR. C adds six-bit shape tags to B. The comparison uses exactly the executable hashes verified in the earlier runs.

The three source builds passed the JavaScript and DOM fixtures. Their DOM states, 39 geometry and style records and JPEG captures matched. JPEG compression can hide pixel differences. The Rust version matched across the three builds. All Preview 23 builds had identical dependency locks.

| Browser | Round 1 | Round 2 | Round 3 | Round 4 | Median |
| --- | ---: | ---: | ---: | ---: | ---: |
| P · Preview 14 | 4.869 | 4.933 | 4.917 | 5.091 | 4.925 |
| A · PR 9 on Preview 22 | 5.279 | 5.126 | 5.279 | 5.275 | 5.277 |
| B · PR 9 on Preview 23 | 5.135 | 5.202 | 5.200 | 5.322 | 5.201 |
| C · Six-bit tags | 5.270 | 5.197 | 5.287 | 5.223 | 5.247 |

Changes are geometric means of within-round score ratios. Positive values are faster. Intervals use paired log ratios with three degrees of freedom. Four pairs give limited precision.

| Comparison | Paired change | Approx. 95% interval | Wins |
| --- | ---: | ---: | ---: |
| PR 9 on Preview 22 vs Preview 14 | +5.80% | +2.02% to +9.73% | 4/4 |
| PR 9 on Preview 23 vs Preview 14 | +5.30% | +4.46% to +6.15% | 4/4 |
| Six-bit tags vs Preview 14 | +5.90% | +1.92% to +10.03% | 4/4 |
| PR 9 on Preview 23 vs PR 9 on Preview 22 | -0.48% | -3.59% to +2.74% | 2/4 |
| Six-bit tags vs PR 9 on Preview 23 | +0.57% | -2.54% to +3.79% | 2/4 |
| Six-bit tags vs PR 9 on Preview 22 | +0.09% | -1.46% to +1.66% | 2/4 |

## Median suite time in milliseconds

Each entry is the median of 40 per-iteration times. The ratio uses B time divided by C time. Values above one favor C. The suite medians are for diagnosis. The benchmark score uses every iteration.

| Suite | P | A | B | C | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| Editor-CodeMirror | 91.78 | 92.01 | 91.28 | 85.53 | 1.07× |
| Editor-TipTap | 272.87 | 266.47 | 278.99 | 268.31 | 1.04× |
| TodoMVC-Lit-Complex-DOM | 82.42 | 78.78 | 81.61 | 79.89 | 1.02× |
| Charts-observable-plot | 265.04 | 223.76 | 228.06 | 224.28 | 1.02× |
| NewsSite-Nuxt | 307.36 | 290.75 | 291.47 | 288.12 | 1.01× |
| TodoMVC-Angular-Complex-DOM | 224.88 | 216.06 | 221.73 | 219.23 | 1.01× |
| TodoMVC-JavaScript-ES5 | 205.69 | 195.56 | 197.76 | 196.28 | 1.01× |
| TodoMVC-jQuery | 763.20 | 686.72 | 695.24 | 690.20 | 1.01× |
| NewsSite-Next | 387.07 | 363.74 | 359.58 | 358.21 | 1.00× |
| TodoMVC-Backbone | 148.34 | 136.76 | 142.08 | 141.54 | 1.00× |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 202.86 | 192.63 | 191.06 | 190.35 | 1.00× |
| TodoMVC-Preact-Complex-DOM | 72.30 | 65.92 | 73.28 | 73.09 | 1.00× |
| TodoMVC-WebComponents | 71.49 | 67.40 | 67.29 | 67.19 | 1.00× |
| Perf-Dashboard | 249.97 | 240.28 | 239.94 | 239.63 | 1.00× |
| React-Stockcharts-SVG | 473.95 | 455.18 | 453.83 | 453.30 | 1.00× |
| TodoMVC-Svelte-Complex-DOM | 60.03 | 57.17 | 57.29 | 57.46 | 1.00× |
| TodoMVC-React-Complex-DOM | 244.46 | 232.68 | 227.73 | 228.83 | 1.00× |
| Charts-chartjs | 238.40 | 222.15 | 214.74 | 216.17 | 0.99× |
| TodoMVC-React-Redux | 282.21 | 267.14 | 264.73 | 267.46 | 0.99× |
| TodoMVC-Vue | 118.69 | 112.72 | 116.48 | 117.81 | 0.99× |

## Page checks

576 separate navigations returned the expected values. Medians are milliseconds. Negative changes indicate less time. Each comparison uses paired time ratios. Intervals use log ratios averaged within each randomized order and its reverse.

| Workload | Preview 11 | Preview 14 | A | B | C | C vs 11 | C vs 14 | C vs A | C vs B | 95% vs B | Wins vs B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 432.032 | 428.656 | 268.384 | 267.615 | 353.364 | -25.20% | -24.99% | +5.20% | +5.51% | -5.88% to +18.27% | 26/60 |
| Cold call | 7.670 | 7.555 | 7.390 | 7.330 | 7.345 | -3.12% | -3.03% | +1.71% | +2.77% | -1.37% to +7.10% | 24/60 |
| Warmed calls | 55.335 | 55.245 | 45.300 | 45.260 | 45.440 | -17.49% | -17.35% | +1.04% | +0.66% | -0.43% to +1.77% | 29/60 |
| Report load | 189.954 | 189.766 | 124.090 | 119.054 | 121.135 | -28.73% | -28.62% | -6.39% | +2.44% | -7.63% to +13.61% | 15/36 |
| Aggregation | 48.790 | 48.305 | 36.985 | 36.495 | 36.495 | -24.79% | -23.22% | +0.39% | -0.19% | -3.13% to +2.84% | 18/36 |

The earlier PR checkpoint is [e5b858e](https://github.com/sanderlingbrowser/sanderling/commit/e5b858e531eacdebbbcdaa0f8498678c46701aad). The table compares both variants with build A, then build C with that earlier checkpoint.

| Workload | Earlier PR ms | B vs A | 95% | Wins | C vs A | 95% | Wins | C vs earlier PR | 95% | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 332.686 | -0.29% | -12.40% to +13.50% | 31/60 | +5.20% | -8.04% to +20.35% | 26/60 | +2.19% | -7.76% to +13.21% | 28/60 |
| Cold call | 7.490 | -1.04% | -3.96% to +1.97% | 30/60 | +1.71% | -2.35% to +5.93% | 31/60 | +0.79% | -3.20% to +4.95% | 37/60 |
| Warmed calls | 45.800 | +0.37% | -0.79% to +1.55% | 28/60 | +1.04% | -0.42% to +2.52% | 27/60 | -0.68% | -1.65% to +0.31% | 35/60 |
| Report load | 183.398 | -8.62% | -18.23% to +2.12% | 23/36 | -6.39% | -12.53% to +0.18% | 21/36 | -20.71% | -25.41% to -15.71% | 27/36 |
| Aggregation | 39.480 | +0.58% | -1.99% to +3.22% | 15/36 | +0.39% | -2.23% to +3.07% | 19/36 | -4.79% | -7.53% to -1.96% | 29/36 |

## Build checks

The warning counts come from the compiler logs for the measured executables. Each number counts messages, which can include multiple messages per function. These jobs recorded the executable digests without uncompressed sizes.

| Build log | Bytes | Control flow changes | Inconsistent counter counts |
| --- | ---: | ---: | ---: |
| [PR 9 on Preview 22](https://github.com/sanderlingbrowser/sanderling/actions/runs/52717163888/job/163153589612) | — | 3,732 | 220 |
| [PR 9 on Preview 23](https://github.com/sanderlingbrowser/sanderling/actions/runs/52806430213/job/163456757242) | — | 3,773 | 220 |
| [Six-bit tags](https://github.com/sanderlingbrowser/sanderling/actions/runs/52808902154/job/163465253349) | — | 3,776 | 220 |

The three builds matched on all 1,657,500 RGB pixel positions in three frames of a mixed image scene. All 508 image rectangles, center colors and hit targets matched their expected values. The scene changes fills, removes elements and inserts both bitmaps and inline SVGs. The same builds passed the separate JavaScript, DOM, geometry and screenshot checks. These results cover the fixed fixtures on this VM.

## Executables

- [Preview 14](https://github.com/sanderlingbrowser/sanderling/tree/v0.1.0-preview.14) used SHA-256 `b7cdde0c0620241cae42b003c1e332098d83806e7519216de7b7c16dd5482b80`.
- [PR 9 on Preview 22](https://github.com/sanderlingbrowser/sanderling/tree/510ec90175383850c512cafdace9267038872c08) used SHA-256 `4e2453bf3ff6f1b05edfd7aae9198d0a69f464e35ff79c67875f20cb86271c79`.
- [PR 9 on Preview 23](https://github.com/sanderlingbrowser/sanderling/tree/f4be6d136c8759e46077047a65c9ca80095279c8) used SHA-256 `28796b19439f6184bc5020806d799977c37a11cb51044ccea4cbcea7627f925c`.
- [Six-bit tags](https://github.com/sanderlingbrowser/sanderling/tree/678376be9c309fb2e613e2182031933c812bcca8) used SHA-256 `c101cc5faaee91ddae113eb925369bdfd1cd81d1043d4678ae26aa590d777c0c`.
