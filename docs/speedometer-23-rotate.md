# Packed tags on a second VM with different positions

Preview 14 scored 6.258 and PR 9 on Preview 23 scored 6.565. Four-bit tags scored 6.636, a paired change of +0.79% against A. Six-bit tags scored 6.668 (+1.42% against A). The target is 30.

[GitHub run](https://github.com/sanderlingbrowser/sanderling/actions/runs/52821578318) · [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) · [Session scores](speedometer-23.csv)

The GitHub Windows Server 2022 VM used 4 logical processors on AMD EPYC 9V74 80-Core Processor. Each session used a fresh process and profile, a visible 850 × 650 CSS viewport and scale 1. Each executable took each position once across the four orders PCBA, CAPB, ABCP, BPAC. The scores were independently reconstructed from all 160 iterations and 9,280 actions.

A is the PR on Preview 23. B stores four bits per property for shapes of up to eight properties. C spreads each tag across six bits of a byte. Both compare candidate names in the original order with full string equality before returning the slot. The old indexed lookup still handles larger shapes. The idea for the tag check came from [Abseil’s Swiss tables](https://abseil.io/about/design/swisstables). The second job rotates A, B and C in the schedule and changes their initial positions in the separate navigation harness. Each browser still runs once in each position. Both jobs used the very same executables.

The three source builds passed the JavaScript and DOM fixtures. Their DOM states, 39 geometry and style records and JPEG captures matched. JPEG compression can hide pixel differences. The Rust version matched across the three builds. All Preview 23 builds had identical dependency locks.

| Browser | Round 1 | Round 2 | Round 3 | Round 4 | Median |
| --- | ---: | ---: | ---: | ---: | ---: |
| P · Preview 14 | 6.203 | 6.264 | 6.252 | 6.442 | 6.258 |
| A · PR 9 on Preview 23 | 6.449 | 6.462 | 6.668 | 6.758 | 6.565 |
| B · Four-bit tags | 6.491 | 6.706 | 6.565 | 6.780 | 6.636 |
| C · Six-bit tags | 6.542 | 6.561 | 6.776 | 6.833 | 6.668 |

Changes are geometric means of within-round score ratios. Positive values are faster. Intervals use paired log ratios with three degrees of freedom. Four pairs give limited precision.

| Comparison | Paired change | Approx. 95% interval | Wins |
| --- | ---: | ---: | ---: |
| PR 9 on Preview 23 vs Preview 14 | +4.67% | +2.31% to +7.08% | 4/4 |
| Four-bit tags vs Preview 14 | +5.49% | +3.81% to +7.20% | 4/4 |
| Six-bit tags vs Preview 14 | +6.16% | +3.69% to +8.68% | 4/4 |
| Four-bit tags vs PR 9 on Preview 23 | +0.79% | -2.64% to +4.34% | 3/4 |
| Six-bit tags vs Four-bit tags | +0.63% | -2.81% to +4.19% | 3/4 |
| Six-bit tags vs PR 9 on Preview 23 | +1.42% | +1.07% to +1.78% | 4/4 |

## Median suite time in milliseconds

Each entry is the median of 40 per-iteration times. The ratio uses B time divided by C time. Values above one favor C. The suite medians are for diagnosis. The benchmark score uses every iteration.

| Suite | P | A | B | C | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 166.53 | 164.75 | 164.77 | 159.39 | 1.03× |
| NewsSite-Nuxt | 231.54 | 228.38 | 225.86 | 220.87 | 1.02× |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 167.42 | 161.16 | 158.21 | 155.23 | 1.02× |
| NewsSite-Next | 277.23 | 265.09 | 264.19 | 259.53 | 1.02× |
| Editor-TipTap | 205.87 | 207.86 | 205.94 | 202.76 | 1.02× |
| TodoMVC-Svelte-Complex-DOM | 47.28 | 45.69 | 45.11 | 44.45 | 1.01× |
| TodoMVC-Angular-Complex-DOM | 178.66 | 175.99 | 172.76 | 170.40 | 1.01× |
| TodoMVC-Lit-Complex-DOM | 66.89 | 65.83 | 64.49 | 63.79 | 1.01× |
| TodoMVC-React-Complex-DOM | 180.33 | 178.90 | 174.93 | 173.06 | 1.01× |
| React-Stockcharts-SVG | 368.67 | 356.35 | 354.47 | 351.66 | 1.01× |
| TodoMVC-Preact-Complex-DOM | 57.70 | 53.60 | 51.70 | 51.37 | 1.01× |
| TodoMVC-Vue | 100.61 | 95.31 | 94.74 | 94.49 | 1.00× |
| Perf-Dashboard | 192.62 | 187.69 | 185.78 | 185.81 | 1.00× |
| Charts-chartjs | 211.11 | 186.36 | 187.33 | 187.85 | 1.00× |
| TodoMVC-jQuery | 595.80 | 549.14 | 547.32 | 549.52 | 1.00× |
| TodoMVC-Backbone | 114.93 | 113.55 | 110.52 | 111.12 | 0.99× |
| Charts-observable-plot | 214.92 | 187.82 | 183.50 | 184.85 | 0.99× |
| Editor-CodeMirror | 75.45 | 74.83 | 72.68 | 73.46 | 0.99× |
| TodoMVC-React-Redux | 203.10 | 199.97 | 193.64 | 196.61 | 0.98× |
| TodoMVC-WebComponents | 59.39 | 55.42 | 54.54 | 55.57 | 0.98× |

## Page checks

576 separate navigations returned the expected values. Medians are milliseconds. Negative changes indicate less time. Each comparison uses paired time ratios. Intervals use log ratios averaged within each randomized order and its reverse.

| Workload | Preview 11 | Preview 14 | A | B | C | C vs 11 | C vs 14 | C vs A | C vs B | 95% vs B | Wins vs B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 356.686 | 354.906 | 178.297 | 174.865 | 177.544 | -45.95% | -45.99% | -1.15% | -0.91% | -11.67% to +11.16% | 18/40 |
| Cold call | 6.385 | 6.335 | 6.130 | 5.895 | 5.915 | -9.28% | -10.82% | -3.95% | -0.78% | -3.99% to +2.53% | 20/40 |
| Warmed calls | 44.460 | 44.620 | 36.115 | 36.155 | 36.225 | -19.80% | -20.73% | -1.71% | -2.35% | -6.09% to +1.55% | 15/40 |
| Report load | 107.684 | 105.658 | 91.479 | 95.003 | 90.290 | -23.90% | -22.84% | -1.68% | -1.85% | -7.01% to +3.59% | 13/24 |
| Aggregation | 37.645 | 37.200 | 28.675 | 30.055 | 28.230 | -24.01% | -23.26% | -0.80% | -2.73% | -6.41% to +1.11% | 15/24 |
| App load | 349.358 | 344.025 | 335.584 | 330.033 | 330.061 | -5.14% | -3.23% | -1.38% | +0.30% | -2.75% to +3.45% | 3/8 |
| App work | 205.170 | 200.570 | 186.305 | 182.735 | 177.070 | -14.24% | -12.07% | -3.58% | -2.20% | -10.07% to +6.35% | 5/8 |
| Layout page load | 353.573 | 348.221 | 343.499 | 339.634 | 336.743 | -4.14% | -2.78% | -1.39% | +0.34% | -3.97% to +4.85% | 4/8 |
| First layout | 90.190 | 87.460 | 86.820 | 82.825 | 82.415 | -7.80% | -5.11% | -4.56% | -0.04% | -11.07% to +12.37% | 5/8 |
| Redraw | 38.480 | 38.210 | 33.685 | 34.035 | 34.240 | -11.09% | -11.27% | +0.78% | +1.52% | -7.53% to +11.47% | 4/8 |
| Restyle | 12.740 | 13.215 | 12.265 | 12.310 | 12.605 | -1.68% | -2.76% | +1.58% | +6.77% | -5.53% to +20.67% | 1/8 |
| Article load | 179.579 | 244.305 | 166.072 | 164.784 | 169.297 | -17.51% | -22.39% | +1.24% | +1.34% | -36.32% to +61.25% | 2/8 |
| Article work | 99.500 | 96.710 | 96.460 | 96.030 | 97.540 | -1.46% | +1.29% | +1.99% | +2.71% | -13.31% to +21.68% | 3/8 |
| Components load | 496.471 | 485.623 | 485.985 | 495.040 | 478.418 | -4.19% | -2.83% | +0.78% | -5.53% | -16.03% to +6.29% | 7/8 |
| Components work | 362.965 | 357.025 | 324.195 | 332.275 | 327.325 | -10.23% | -7.87% | +1.02% | -4.63% | -15.05% to +7.06% | 5/8 |

The earlier PR checkpoint is [e5b858e](https://github.com/sanderlingbrowser/sanderling/commit/e5b858e531eacdebbbcdaa0f8498678c46701aad). The table compares both variants with build A, then build C with that earlier checkpoint.

| Workload | Earlier PR ms | B vs A | 95% | Wins | C vs A | 95% | Wins | C vs earlier PR | 95% | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 185.094 | -0.24% | -10.01% to +10.59% | 24/40 | -1.15% | -10.13% to +8.72% | 22/40 | -1.82% | -8.62% to +5.47% | 33/40 |
| Cold call | 6.185 | -3.19% | -6.59% to +0.33% | 38/40 | -3.95% | -6.04% to -1.81% | 34/40 | -5.44% | -7.59% to -3.23% | 36/40 |
| Warmed calls | 37.455 | +0.65% | -2.56% to +3.96% | 19/40 | -1.71% | -4.51% to +1.16% | 20/40 | -4.47% | -6.41% to -2.49% | 38/40 |
| Report load | 98.990 | +0.17% | -6.24% to +7.02% | 12/24 | -1.68% | -8.79% to +5.98% | 12/24 | -8.86% | -15.44% to -1.78% | 20/24 |
| Aggregation | 29.365 | +1.98% | -0.96% to +5.00% | 9/24 | -0.80% | -4.39% to +2.93% | 12/24 | -3.92% | -6.82% to -0.93% | 18/24 |
| App load | 341.953 | -1.67% | -4.03% to +0.75% | 5/8 | -1.38% | -5.83% to +3.28% | 6/8 | -3.84% | -7.02% to -0.54% | 7/8 |
| App work | 194.175 | -1.41% | -6.80% to +4.28% | 5/8 | -3.58% | -12.08% to +5.73% | 7/8 | -10.34% | -16.66% to -3.53% | 8/8 |
| Layout page load | 352.897 | -1.72% | -3.71% to +0.30% | 5/8 | -1.39% | -6.91% to +4.46% | 5/8 | -3.78% | -7.84% to +0.46% | 7/8 |
| First layout | 87.545 | -4.53% | -15.02% to +7.27% | 5/8 | -4.56% | -12.21% to +3.75% | 6/8 | -4.71% | -7.54% to -1.80% | 6/8 |
| Redraw | 37.935 | -0.73% | -6.84% to +5.78% | 3/8 | +0.78% | -5.74% to +7.75% | 3/8 | -12.57% | -16.38% to -8.58% | 8/8 |
| Restyle | 12.920 | -4.86% | -19.92% to +13.03% | 4/8 | +1.58% | -13.59% to +19.42% | 3/8 | -3.17% | -20.96% to +18.61% | 5/8 |
| Article load | 248.096 | -0.10% | -35.23% to +54.10% | 5/8 | +1.24% | -4.86% to +7.73% | 3/8 | -23.31% | -51.22% to +20.56% | 8/8 |
| Article work | 99.015 | -0.70% | -12.23% to +12.34% | 5/8 | +1.99% | -9.54% to +14.98% | 4/8 | +0.14% | -8.08% to +9.09% | 4/8 |
| Components load | 499.204 | +6.67% | -3.08% to +17.39% | 1/8 | +0.78% | -10.64% to +13.65% | 5/8 | -6.07% | -12.98% to +1.39% | 7/8 |
| Components work | 353.735 | +5.92% | -3.77% to +16.59% | 2/8 | +1.02% | -1.99% to +4.12% | 3/8 | -9.29% | -17.06% to -0.79% | 7/8 |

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
