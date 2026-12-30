# Preview 23 with and without PR 9

Preview 14 scored 5.638 and PR 9 on Preview 22 scored 5.955. Stock Preview 23 scored 5.860, a paired change of -0.30% against A. PR 9 on Preview 23 scored 5.935 (+1.09% against A). The target is 30.

[GitHub run](https://github.com/sanderlingbrowser/sanderling/actions/runs/52806430213) · [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) · [Session scores](speedometer-23.csv)

The GitHub Windows Server 2022 VM used 4 logical processors on AMD EPYC 9V74 80-Core Processor. Each session used a fresh process and profile, a visible 850 × 650 CSS viewport and scale 1. Each executable took each position once across the four orders PACB, ABPC, BCAP, CPBA. The scores were independently reconstructed from all 160 iterations and 9,280 actions.

A reuses the exact PR 9 executable from the Preview 22 trials. B builds Preview 23 from main. C applies the PR to the same Preview 23 source. The runtime difference between B and C is confined to J8 scheduling and loop inlining in machine.rs. All three builds use the same Windows compiler profile. Preview 23 includes its own clipboard code and changes the lockfile.

The three source builds passed the JavaScript and DOM fixtures. Their DOM states, 39 geometry and style records and JPEG captures matched. JPEG compression can hide pixel differences. The Rust version matched across the three builds. All Preview 23 builds had identical dependency locks.

| Browser | Round 1 | Round 2 | Round 3 | Round 4 | Median |
| --- | ---: | ---: | ---: | ---: | ---: |
| P · Preview 14 | 5.526 | 5.583 | 5.693 | 5.751 | 5.638 |
| A · PR 9 on Preview 22 | 5.921 | 5.699 | 5.988 | 6.015 | 5.955 |
| B · Stock Preview 23 | 5.821 | 5.878 | 5.843 | 6.006 | 5.860 |
| C · PR 9 on Preview 23 | 5.995 | 5.875 | 5.816 | 6.198 | 5.935 |

Changes are geometric means of within-round score ratios. Positive values are faster. Intervals use paired log ratios with three degrees of freedom. Four pairs give limited precision.

| Comparison | Paired change | Approx. 95% interval | Wins |
| --- | ---: | ---: | ---: |
| PR 9 on Preview 22 vs Preview 14 | +4.73% | +1.45% to +8.12% | 4/4 |
| Stock Preview 23 vs Preview 14 | +4.41% | +2.42% to +6.45% | 4/4 |
| PR 9 on Preview 23 vs Preview 14 | +5.88% | +1.38% to +10.57% | 4/4 |
| Stock Preview 23 vs PR 9 on Preview 22 | -0.30% | -4.12% to +3.67% | 1/4 |
| PR 9 on Preview 23 vs Stock Preview 23 | +1.40% | -1.64% to +4.54% | 2/4 |
| PR 9 on Preview 23 vs PR 9 on Preview 22 | +1.09% | -3.31% to +5.70% | 3/4 |

## Median suite time in milliseconds

Each entry is the median of 40 per-iteration times. The ratio uses B time divided by C time. Values above one favor C. The suite medians are for diagnosis. The benchmark score uses every iteration.

| Suite | P | A | B | C | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| React-Stockcharts-SVG | 412.29 | 410.07 | 420.43 | 406.45 | 1.03× |
| TodoMVC-Lit-Complex-DOM | 74.36 | 72.58 | 74.31 | 71.90 | 1.03× |
| Perf-Dashboard | 213.42 | 209.76 | 213.60 | 206.75 | 1.03× |
| TodoMVC-Preact-Complex-DOM | 63.23 | 61.07 | 65.00 | 63.41 | 1.03× |
| Charts-observable-plot | 235.25 | 207.22 | 211.58 | 206.83 | 1.02× |
| NewsSite-Next | 311.30 | 299.67 | 301.97 | 295.43 | 1.02× |
| NewsSite-Nuxt | 264.48 | 251.04 | 257.82 | 254.43 | 1.01× |
| TodoMVC-React-Redux | 230.49 | 221.65 | 218.64 | 216.60 | 1.01× |
| TodoMVC-jQuery | 672.06 | 604.05 | 614.37 | 608.72 | 1.01× |
| TodoMVC-React-Complex-DOM | 200.20 | 196.54 | 195.40 | 193.82 | 1.01× |
| TodoMVC-WebComponents | 65.27 | 62.45 | 62.76 | 62.41 | 1.01× |
| Charts-chartjs | 227.61 | 213.15 | 204.90 | 203.84 | 1.01× |
| TodoMVC-JavaScript-ES5 | 183.97 | 177.00 | 180.23 | 179.53 | 1.00× |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 181.33 | 176.39 | 172.64 | 172.15 | 1.00× |
| Editor-CodeMirror | 81.17 | 80.40 | 81.83 | 81.75 | 1.00× |
| TodoMVC-Backbone | 130.85 | 123.99 | 128.17 | 128.13 | 1.00× |
| Editor-TipTap | 229.37 | 224.36 | 229.44 | 229.68 | 1.00× |
| TodoMVC-Svelte-Complex-DOM | 53.32 | 51.85 | 50.57 | 51.64 | 0.98× |
| TodoMVC-Vue | 111.92 | 107.93 | 107.33 | 110.32 | 0.97× |
| TodoMVC-Angular-Complex-DOM | 195.31 | 193.94 | 187.48 | 193.37 | 0.97× |

## Page checks

192 separate navigations returned the expected values. Medians are milliseconds. Negative changes indicate less time. Each comparison uses paired time ratios. Intervals use log ratios averaged within each randomized order and its reverse.

| Workload | Preview 11 | Preview 14 | A | B | C | C vs 11 | C vs 14 | C vs A | C vs B | 95% vs B | Wins vs B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 384.743 | 384.870 | 192.994 | 354.321 | 195.305 | -44.49% | -43.92% | +4.74% | -29.00% | -38.18% to -18.45% | 15/20 |
| Cold call | 6.925 | 7.025 | 6.415 | 6.520 | 6.605 | -7.88% | -9.16% | +2.74% | -1.13% | -9.67% to +8.21% | 9/20 |
| Warmed calls | 49.345 | 49.255 | 39.800 | 44.645 | 40.320 | -20.00% | -20.11% | +1.26% | -11.35% | -14.46% to -8.12% | 19/20 |
| Report load | 169.741 | 166.044 | 99.406 | 98.726 | 96.432 | -36.20% | -36.20% | -4.15% | -2.40% | -6.49% to +1.88% | 9/12 |
| Aggregation | 40.520 | 43.580 | 30.695 | 31.105 | 31.385 | -23.44% | -25.88% | +2.14% | +0.07% | -5.56% to +6.04% | 4/12 |

The earlier PR checkpoint is [e5b858e](https://github.com/sanderlingbrowser/sanderling/commit/e5b858e531eacdebbbcdaa0f8498678c46701aad). The table compares both variants with build A, then build C with that earlier checkpoint.

| Workload | Earlier PR ms | B vs A | 95% | Wins | C vs A | 95% | Wins | C vs earlier PR | 95% | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 209.553 | +47.52% | +28.10% to +69.88% | 4/20 | +4.74% | -5.34% to +15.90% | 9/20 | -4.05% | -12.40% to +5.08% | 17/20 |
| Cold call | 6.955 | +3.91% | -2.91% to +11.21% | 10/20 | +2.74% | -2.67% to +8.44% | 9/20 | -8.40% | -14.29% to -2.10% | 17/20 |
| Warmed calls | 41.495 | +14.22% | +9.92% to +18.69% | 0/20 | +1.26% | -4.71% to +7.61% | 9/20 | -3.87% | -6.29% to -1.39% | 17/20 |
| Report load | 108.376 | -1.80% | -5.40% to +1.93% | 7/12 | -4.15% | -5.44% to -2.85% | 8/12 | -13.66% | -23.80% to -2.16% | 12/12 |
| Aggregation | 32.785 | +2.07% | -4.55% to +9.15% | 4/12 | +2.14% | -5.91% to +10.88% | 5/12 | -4.82% | -9.39% to -0.02% | 9/12 |

## Build checks

The warning counts come from the compiler logs for the measured executables. Each number counts messages, which can include multiple messages per function. These jobs recorded the executable digests without uncompressed sizes.

| Build log | Bytes | Control flow changes | Inconsistent counter counts |
| --- | ---: | ---: | ---: |
| [PR 9 on Preview 22](https://github.com/sanderlingbrowser/sanderling/actions/runs/52717163888/job/163153589612) | — | 3,732 | 220 |
| [Stock Preview 23](https://github.com/sanderlingbrowser/sanderling/actions/runs/52806430213/job/163456757665) | — | 3,770 | 220 |
| [PR 9 on Preview 23](https://github.com/sanderlingbrowser/sanderling/actions/runs/52806430213/job/163456757242) | — | 3,773 | 220 |

The three builds matched on all 1,657,500 RGB pixel positions in three frames of a mixed image scene. All 508 image rectangles, center colors and hit targets matched their expected values. The scene changes fills, removes elements and inserts both bitmaps and inline SVGs. The same builds passed the separate JavaScript, DOM, geometry and screenshot checks. These results cover the fixed fixtures on this VM.

## Executables

- [Preview 14](https://github.com/sanderlingbrowser/sanderling/tree/v0.1.0-preview.14) used SHA-256 `b7cdde0c0620241cae42b003c1e332098d83806e7519216de7b7c16dd5482b80`.
- [PR 9 on Preview 22](https://github.com/sanderlingbrowser/sanderling/tree/510ec90175383850c512cafdace9267038872c08) used SHA-256 `4e2453bf3ff6f1b05edfd7aae9198d0a69f464e35ff79c67875f20cb86271c79`.
- [Stock Preview 23](https://github.com/sanderlingbrowser/sanderling/tree/e9e7488a28577ad0c2d98c1590e2c76d0abc3954) used SHA-256 `1221aa535b69e08b8541e48e353966746c588aa2d1fd8e1516ab1f27a3e0a111`.
- [PR 9 on Preview 23](https://github.com/sanderlingbrowser/sanderling/tree/f4be6d136c8759e46077047a65c9ca80095279c8) used SHA-256 `28796b19439f6184bc5020806d799977c37a11cb51044ccea4cbcea7627f925c`.
