# Avoiding a wait for image keys in inline SVG layout

Preview 14 scored 6.073 and the current PR scored 6.550. Shared image keys scored 6.525, a paired change of +0.07% against the PR. Early request scored 6.562 (+0.47% against the PR). The target is 30.

[GitHub run](https://github.com/sanderlingbrowser/sanderling/actions/runs/52787773760) · [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) · [Session scores](speedometer-22.csv)

The [initial job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52782217489) built both variants. It stopped before scoring because the image capture check expected a color that the second scene had deliberately removed. The comparison reused those binaries and checked a color visible in all three scenes, in addition to every image center and full-frame equality.

The GitHub Windows Server 2022 VM used 4 logical processors on AMD EPYC 9V74 80-Core Processor. Each session used a fresh process and profile, a visible 850 × 650 CSS viewport and scale 1. Each executable took each position once across the four orders PACB, ABPC, BCAP and CPBA. The scores were independently reconstructed from all 160 iterations and 9,280 actions.

B borrows unused WebRender keys from the webview’s image cache when enough remain for bitmap requests. C asks for its first batch during box construction and consumes the reply on demand. The two builds test the changes independently. Both fall back to the existing allocation path.

The three Preview 22 builds passed the JavaScript and DOM fixtures. Their DOM states, 39 geometry and style records and JPEG captures matched. JPEG compression can hide pixel differences. The Rust version and lockfile matched across the three builds.

| Browser | Round 1 | Round 2 | Round 3 | Round 4 | Median |
| --- | ---: | ---: | ---: | ---: | ---: |
| P · Preview 14 | 6.103 | 6.078 | 6.068 | 6.064 | 6.073 |
| A · PR 9 on Preview 22 | 6.548 | 6.552 | 6.364 | 6.569 | 6.550 |
| B · Shared image keys | 6.523 | 6.539 | 6.460 | 6.527 | 6.525 |
| C · Early request | 6.558 | 6.574 | 6.457 | 6.566 | 6.562 |

Changes are geometric means of within-round score ratios. Positive values are faster. Intervals use paired log ratios with three degrees of freedom. Four pairs give limited precision.

| Comparison | Paired change | Approx. 95% interval | Wins |
| --- | ---: | ---: | ---: |
| PR 9 on Preview 22 vs Preview 14 | +7.07% | +4.65% to +9.54% | 4/4 |
| Shared image keys vs Preview 14 | +7.15% | +6.24% to +8.06% | 4/4 |
| Early request vs Preview 14 | +7.57% | +6.21% to +8.96% | 4/4 |
| Shared image keys vs PR 9 on Preview 22 | +0.07% | -1.46% to +1.62% | 1/4 |
| Early request vs Shared image keys | +0.40% | -0.08% to +0.88% | 3/4 |
| Early request vs PR 9 on Preview 22 | +0.47% | -0.60% to +1.54% | 3/4 |

## Median suite time in milliseconds

Each entry is the median of 40 per-iteration times. The ratio uses B time divided by C time. Values above one favor C. The suite medians are for diagnosis. The benchmark score uses every iteration.

| Suite | P | A | B | C | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| Editor-CodeMirror | 79.18 | 72.94 | 77.92 | 74.36 | 1.05× |
| TodoMVC-JavaScript-ES5 | 170.21 | 160.14 | 163.81 | 160.53 | 1.02× |
| TodoMVC-Lit-Complex-DOM | 69.91 | 66.15 | 66.60 | 65.44 | 1.02× |
| TodoMVC-Svelte-Complex-DOM | 50.33 | 46.88 | 48.04 | 47.24 | 1.02× |
| NewsSite-Nuxt | 239.83 | 225.62 | 227.31 | 224.02 | 1.01× |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 171.40 | 161.90 | 159.24 | 157.04 | 1.01× |
| TodoMVC-jQuery | 611.21 | 548.65 | 552.36 | 549.43 | 1.01× |
| Perf-Dashboard | 198.70 | 188.63 | 190.51 | 189.60 | 1.00× |
| NewsSite-Next | 287.08 | 274.02 | 270.04 | 269.17 | 1.00× |
| TodoMVC-Backbone | 120.61 | 113.45 | 112.04 | 111.87 | 1.00× |
| Charts-chartjs | 214.54 | 189.67 | 189.25 | 189.05 | 1.00× |
| TodoMVC-React-Redux | 207.50 | 199.62 | 197.68 | 197.66 | 1.00× |
| TodoMVC-React-Complex-DOM | 182.88 | 177.98 | 178.42 | 178.53 | 1.00× |
| TodoMVC-Vue | 101.96 | 97.73 | 97.20 | 97.33 | 1.00× |
| Editor-TipTap | 215.79 | 204.34 | 205.63 | 205.98 | 1.00× |
| React-Stockcharts-SVG | 387.55 | 371.90 | 365.73 | 368.68 | 0.99× |
| Charts-observable-plot | 216.83 | 185.98 | 186.19 | 187.90 | 0.99× |
| TodoMVC-Preact-Complex-DOM | 59.02 | 56.27 | 55.03 | 55.76 | 0.99× |
| TodoMVC-Angular-Complex-DOM | 181.42 | 172.75 | 172.57 | 178.30 | 0.97× |
| TodoMVC-WebComponents | 62.22 | 55.99 | 53.35 | 55.25 | 0.97× |

## Pricing and reports

192 separate navigations returned the expected values. Medians are milliseconds. Negative changes indicate less time. Each comparison uses paired time ratios. Intervals use log ratios averaged within each randomized order and its reverse.

| Workload | Preview 11 | Preview 14 | A | B | C | C vs 11 | C vs 14 | C vs A | C vs B | 95% vs B | Wins vs B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 357.837 | 354.768 | 174.530 | 177.091 | 176.985 | -43.07% | -43.77% | +7.63% | +4.26% | -10.12% to +20.94% | 12/20 |
| Cold call | 6.355 | 6.325 | 5.905 | 5.900 | 5.890 | -8.51% | -8.81% | -2.48% | -8.06% | -15.67% to +0.23% | 13/20 |
| Warmed calls | 44.750 | 44.565 | 36.235 | 36.085 | 36.290 | -18.78% | -18.18% | +0.38% | +1.84% | -1.27% to +5.04% | 10/20 |
| Report load | 105.055 | 102.450 | 92.064 | 93.377 | 90.936 | -17.24% | -18.01% | -1.34% | -0.86% | -3.17% to +1.51% | 7/12 |
| Aggregation | 37.575 | 37.195 | 27.890 | 28.730 | 29.850 | -22.08% | -22.27% | +4.64% | +4.03% | +0.28% to +7.93% | 4/12 |

The earlier PR checkpoint is [e5b858e](https://github.com/sanderlingbrowser/sanderling/commit/e5b858e531eacdebbbcdaa0f8498678c46701aad). The table compares both variants with build A, then build C with that earlier checkpoint.

| Workload | Earlier PR ms | B vs A | 95% | Wins | C vs A | 95% | Wins | C vs earlier PR | 95% | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 187.104 | +3.23% | -2.33% to +9.11% | 6/20 | +7.63% | -5.21% to +22.22% | 7/20 | -1.70% | -18.57% to +18.66% | 15/20 |
| Cold call | 6.310 | +6.07% | -2.27% to +15.12% | 9/20 | -2.48% | -8.69% to +4.15% | 13/20 | -9.37% | -15.86% to -2.37% | 18/20 |
| Warmed calls | 37.625 | -1.43% | -4.79% to +2.04% | 10/20 | +0.38% | -2.38% to +3.22% | 8/20 | -3.27% | -5.83% to -0.64% | 18/20 |
| Report load | 98.176 | -0.48% | -6.28% to +5.67% | 6/12 | -1.34% | -7.31% to +5.02% | 5/12 | -8.20% | -13.24% to -2.87% | 7/12 |
| Aggregation | 29.970 | +0.58% | -3.24% to +4.55% | 5/12 | +4.64% | -1.08% to +10.69% | 2/12 | -2.50% | -8.26% to +3.62% | 5/12 |

## Build checks

The warning counts come from the compiler logs for the measured executables. Each number counts messages, which can include multiple messages per function. The earlier control recorded its digest without its size.

| Build log | Bytes | Control flow changes | Inconsistent counter counts |
| --- | ---: | ---: | ---: |
| [PR 9 on Preview 22](https://github.com/sanderlingbrowser/sanderling/actions/runs/52717163888/job/163153589612) | — | 3,732 | 220 |
| [Shared image keys](https://github.com/sanderlingbrowser/sanderling/actions/runs/52782217489/job/163373727327) | 150,863,360 | 3,725 | 220 |
| [Early request](https://github.com/sanderlingbrowser/sanderling/actions/runs/52782217489/job/163373727918) | 150,888,448 | 3,735 | 220 |

The three builds matched on all 1,657,500 RGB pixel positions in three frames of a mixed image scene. All 508 image rectangles, center colors and hit targets matched their expected values. The scene changes fills, removes elements and inserts both bitmaps and inline SVGs. The same builds passed the separate JavaScript, DOM, geometry and screenshot checks. These results cover the fixed fixtures on this VM.

## Executables

- [Preview 14](https://github.com/sanderlingbrowser/sanderling/tree/v0.1.0-preview.14) used SHA-256 `b7cdde0c0620241cae42b003c1e332098d83806e7519216de7b7c16dd5482b80`.
- [PR 9 on Preview 22](https://github.com/sanderlingbrowser/sanderling/tree/510ec90175383850c512cafdace9267038872c08) used SHA-256 `4e2453bf3ff6f1b05edfd7aae9198d0a69f464e35ff79c67875f20cb86271c79`.
- [Shared image keys](https://github.com/sanderlingbrowser/sanderling/tree/4856cf9d1e89891b9d4175a86fc9e56ed06f9cf3) used SHA-256 `0149d109610571782f6098a2979429c3bb3aa1b26efcd8415538f3f01ecb7641`.
- [Early request](https://github.com/sanderlingbrowser/sanderling/tree/8cdca289cc0637dfeb826cd9f28c20f9ca361daa) used SHA-256 `2165753c2d8df1758f9ddf869a5ec1b188173a4ede10d046dd64ec03454fed51`.
