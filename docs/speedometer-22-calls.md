# Passing execution data and return values between J8 tiers

Preview 14 scored 6.354 and the current PR scored 6.779. Prepared entry scored 6.734, a paired change of -0.61% against the PR. Direct return value scored 6.772 (+0.04% against the PR). The target is 30.

[GitHub run](https://github.com/sanderlingbrowser/sanderling/actions/runs/52766310479) · [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) · [Session data](speedometer-22.csv)

The GitHub Windows Server 2022 VM used 4 logical processors on AMD EPYC 9V74 80-Core Processor. Each session used a fresh process and profile, a visible 850 × 650 CSS viewport and scale 1. Each executable took each position once across the four orders PACB, ABPC, BCAP and CPBA. The scores were independently reconstructed from all 160 iterations and 9,280 actions.

The two trials are independent. B keeps the execution data selected with a machine entry until launch or a nested call consumes it. C delivers the live return value through an existing helper argument. Its slow path no longer has to look up the bytecode instruction to find the source register. Both keep the original generic constructor and exception handling.

The three Preview 22 builds passed the JavaScript and DOM fixtures. Their DOM states, 39 geometry and style records and JPEG captures matched. JPEG compression can hide pixel differences. The Rust version and lockfile matched across the three builds.

| Browser | Round 1 | Round 2 | Round 3 | Round 4 | Median |
| --- | ---: | ---: | ---: | ---: | ---: |
| P · Preview 14 | 6.196 | 6.345 | 6.363 | 6.363 | 6.354 |
| A · PR 9 on Preview 22 | 6.806 | 6.799 | 6.758 | 6.694 | 6.779 |
| B · Prepared entry | 6.677 | 6.732 | 6.747 | 6.736 | 6.734 |
| C · Direct return value | 6.743 | 6.705 | 6.800 | 6.819 | 6.772 |

Changes are geometric means of within-round score ratios. Positive values are faster. Intervals use paired log ratios with three degrees of freedom. Four pairs give limited precision.

| Comparison | Paired change | Approx. 95% interval | Wins |
| --- | ---: | ---: | ---: |
| PR 9 on Preview 22 vs Preview 14 | +7.09% | +3.98% to +10.29% | 4/4 |
| Prepared entry vs Preview 14 | +6.44% | +5.05% to +7.85% | 4/4 |
| Direct return value vs Preview 14 | +7.13% | +5.07% to +9.22% | 4/4 |
| Prepared entry vs PR 9 on Preview 22 | -0.61% | -2.32% to +1.13% | 1/4 |
| Direct return value vs Prepared entry | +0.65% | -0.51% to +1.82% | 3/4 |
| Direct return value vs PR 9 on Preview 22 | +0.04% | -2.30% to +2.43% | 2/4 |

## Median suite time in milliseconds

Each entry is the median of 40 per-iteration times. The ratio uses B time divided by C time. Values above one favor C. The suite medians are for diagnosis. The benchmark score uses every iteration.

| Suite | P | A | B | C | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| TodoMVC-Svelte-Complex-DOM | 46.14 | 44.03 | 44.64 | 42.96 | 1.04× |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 164.10 | 153.20 | 156.82 | 151.00 | 1.04× |
| TodoMVC-WebComponents | 58.17 | 52.96 | 53.76 | 52.84 | 1.02× |
| TodoMVC-Lit-Complex-DOM | 66.44 | 64.09 | 64.00 | 63.01 | 1.02× |
| TodoMVC-jQuery | 597.18 | 539.43 | 545.05 | 538.29 | 1.01× |
| Charts-observable-plot | 210.94 | 181.61 | 183.38 | 181.16 | 1.01× |
| NewsSite-Nuxt | 232.68 | 218.11 | 220.75 | 218.56 | 1.01× |
| TodoMVC-React-Redux | 204.18 | 193.82 | 197.78 | 196.03 | 1.01× |
| Editor-CodeMirror | 73.25 | 70.36 | 72.14 | 71.67 | 1.01× |
| TodoMVC-Preact-Complex-DOM | 56.79 | 52.75 | 53.32 | 53.01 | 1.01× |
| TodoMVC-Vue | 99.23 | 93.50 | 94.29 | 94.08 | 1.00× |
| Editor-TipTap | 205.16 | 198.34 | 198.39 | 198.07 | 1.00× |
| TodoMVC-Angular-Complex-DOM | 178.06 | 171.06 | 170.26 | 169.99 | 1.00× |
| TodoMVC-JavaScript-ES5 | 164.78 | 156.31 | 156.58 | 156.36 | 1.00× |
| NewsSite-Next | 276.17 | 258.98 | 260.49 | 260.56 | 1.00× |
| Charts-chartjs | 204.98 | 180.71 | 181.36 | 182.06 | 1.00× |
| Perf-Dashboard | 192.02 | 184.55 | 184.75 | 185.91 | 0.99× |
| TodoMVC-Backbone | 117.57 | 108.21 | 108.93 | 109.93 | 0.99× |
| TodoMVC-React-Complex-DOM | 179.54 | 172.21 | 171.78 | 174.08 | 0.99× |
| React-Stockcharts-SVG | 361.41 | 344.28 | 340.72 | 353.82 | 0.96× |

## Pricing and reports

192 separate navigations returned the expected values. Medians are milliseconds. Negative changes indicate less time. Each comparison uses paired time ratios. Intervals use log ratios averaged within each randomized order and its reverse.

| Workload | Preview 11 | Preview 14 | A | B | C | C vs 11 | C vs 14 | C vs A | C vs B | 95% vs B | Wins vs B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 354.916 | 352.726 | 175.341 | 174.820 | 172.844 | -48.00% | -50.79% | -6.52% | -9.00% | -19.68% to +3.09% | 14/20 |
| Cold call | 6.320 | 6.310 | 5.865 | 5.890 | 5.810 | -11.52% | -11.86% | -2.75% | -1.97% | -8.02% to +4.49% | 14/20 |
| Warmed calls | 44.425 | 44.735 | 36.220 | 36.005 | 36.345 | -17.62% | -18.23% | +1.31% | +1.26% | -2.47% to +5.12% | 4/20 |
| Report load | 105.626 | 128.196 | 95.460 | 90.016 | 91.892 | -21.04% | -24.76% | -3.33% | +1.04% | -4.90% to +7.35% | 6/12 |
| Aggregation | 38.650 | 38.135 | 27.175 | 26.860 | 29.585 | -22.57% | -22.75% | +4.86% | +6.87% | +1.01% to +13.08% | 3/12 |

The earlier PR checkpoint is [e5b858e](https://github.com/sanderlingbrowser/sanderling/commit/e5b858e531eacdebbbcdaa0f8498678c46701aad). The table compares both variants with build A, then build C with that earlier checkpoint.

| Workload | Earlier PR ms | B vs A | 95% | Wins | C vs A | 95% | Wins | C vs earlier PR | 95% | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 181.273 | +2.73% | -12.94% to +21.24% | 11/20 | -6.52% | -13.02% to +0.48% | 17/20 | -9.20% | -16.76% to -0.94% | 19/20 |
| Cold call | 6.275 | -0.80% | -8.31% to +7.32% | 8/20 | -2.75% | -10.75% to +5.97% | 9/20 | -9.57% | -15.09% to -3.70% | 19/20 |
| Warmed calls | 37.270 | +0.06% | -2.61% to +2.79% | 10/20 | +1.31% | -0.88% to +3.56% | 8/20 | -1.54% | -3.77% to +0.74% | 17/20 |
| Report load | 98.817 | -4.33% | -9.42% to +1.06% | 9/12 | -3.33% | -8.34% to +1.94% | 8/12 | -6.37% | -12.13% to -0.23% | 9/12 |
| Aggregation | 29.595 | -1.88% | -9.38% to +6.24% | 5/12 | +4.86% | -0.19% to +10.17% | 5/12 | -1.01% | -4.43% to +2.52% | 7/12 |

## Build checks

The warning counts come from the compiler logs for the measured executables. Each number counts messages, which can include multiple messages per function. The earlier control recorded its digest without its size.

| Build log | Bytes | Control flow changes | Inconsistent counter counts |
| --- | ---: | ---: | ---: |
| [PR 9 on Preview 22](https://github.com/sanderlingbrowser/sanderling/actions/runs/52717163888/job/163153589612) | — | 3,732 | 220 |
| [Prepared entry](https://github.com/sanderlingbrowser/sanderling/actions/runs/52766310479/job/163319477739) | 150,863,360 | 3,734 | 220 |
| [Direct return value](https://github.com/sanderlingbrowser/sanderling/actions/runs/52766310479/job/163319477040) | 150,862,336 | 3,734 | 220 |

[Prepared entry](https://github.com/sanderlingbrowser/sanderling/actions/runs/52766310479/job/163319477381) passed 42 tests with 2 ignored.

[Direct return value](https://github.com/sanderlingbrowser/sanderling/actions/runs/52766310479/job/163319477415) passed 42 tests with 2 ignored.

The browser checks on the PR and both trials cover exact return values including negative zero, NaN, symbols, BigInt and objects, recursive calls, finally blocks, exceptions and constructor return rules. The geometry, style and screenshot checks compare both trials with the PR.

## Executables

- [Preview 14](https://github.com/sanderlingbrowser/sanderling/tree/v0.1.0-preview.14) used SHA-256 `b7cdde0c0620241cae42b003c1e332098d83806e7519216de7b7c16dd5482b80`.
- [PR 9 on Preview 22](https://github.com/sanderlingbrowser/sanderling/tree/510ec90175383850c512cafdace9267038872c08) used SHA-256 `4e2453bf3ff6f1b05edfd7aae9198d0a69f464e35ff79c67875f20cb86271c79`.
- [Prepared entry](https://github.com/sanderlingbrowser/sanderling/tree/f77ed4e96375cb77048719c149b2b8c3d55dc06a) used SHA-256 `12ce78eb699b2b238e15d4d04a1118239f90d7d067bb9a4495a2673ba614eae3`.
- [Direct return value](https://github.com/sanderlingbrowser/sanderling/tree/4899ef828f48cd829491e12c649f189de714741c) used SHA-256 `bb35bd437108be8db48fa21effe29689f0ca7033b07c126c737f8b06fc7c6ff0`.
