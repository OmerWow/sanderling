# Six-bit property tags on Linux x64

The [Linux VM](https://github.com/sanderlingbrowser/sanderling/actions/runs/52833795142) ran all six orders of [Preview 14](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.14) (P), [six-bit tags](https://github.com/sanderlingbrowser/sanderling/tree/678376be9c309fb2e613e2182031933c812bcca8) (T) and the [PR on Preview 23](https://github.com/sanderlingbrowser/sanderling/tree/f4be6d136c8759e46077047a65c9ca80095279c8) (J). Its 4 virtual CPUs used Intel(R) Xeon(R) 6975P-C. Each session had a visible 1280 × 900 viewport at scale 1 on Xvfb with Mesa. The browser started fresh with the same filter lists each time.

The release came from the published archive. The [control](https://github.com/sanderlingbrowser/sanderling/actions/runs/52821884974) and [trial](https://github.com/sanderlingbrowser/sanderling/actions/runs/52830272726) used the same Rust version, dependency lock, compiler record and strip step. Only the shape storage file differs in their runtime sources. These numbers are separate from the Windows comparisons.

Recalculation of all 10,440 [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) actions matched every reported score. Each score is the mean of the full ten iterations. The paired change is the geometric mean of the within-round score ratios. The approximate 95% intervals use six paired log ratios on one VM.

| Round | Order | Preview 14 | Six-bit tags | PR on Preview 23 |
| ---: | --- | ---: | ---: | ---: |
| 1 | PTJ | 8.12274 | 8.14379 | 8.09766 |
| 2 | JTP | 8.16916 | 8.15433 | 8.10246 |
| 3 | TJP | 8.17574 | 8.03625 | 7.97425 |
| 4 | PJT | 8.25017 | 8.14348 | 8.04321 |
| 5 | JPT | 8.14266 | 8.18153 | 8.10715 |
| 6 | TPJ | 7.86600 | 7.87945 | 7.85776 |
| Median |  | 8.15591 | 8.14363 | 8.07044 |

| Comparison | Score change | Approx. 95% interval | Wins |
| --- | ---: | ---: | ---: |
| Six-bit tags vs Preview 14 | -0.38% | -1.33% to +0.57% | 3/6 |
| PR on Preview 23 vs Preview 14 | -1.11% | -2.26% to +0.05% | 0/6 |
| Six-bit tags vs PR on Preview 23 | +0.74% | +0.39% to +1.08% | 6/6 |

The trial would need 3.68× its measured median to reach 30 on this VM. [Session CSV](speedometer-23-linux-tags.csv)

## Suite medians in milliseconds

Each entry covers 60 iterations for one executable. Lower times are faster.

| Suite | Preview 14 | Six-bit tags | PR on Preview 23 |
| --- | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 119.28 | 128.49 | 130.25 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 116.91 | 119.98 | 122.70 |
| TodoMVC-WebComponents | 42.07 | 39.86 | 39.56 |
| TodoMVC-React-Complex-DOM | 157.88 | 155.39 | 155.49 |
| TodoMVC-React-Redux | 182.17 | 181.09 | 183.69 |
| TodoMVC-Backbone | 95.23 | 94.06 | 95.97 |
| TodoMVC-Angular-Complex-DOM | 155.85 | 153.01 | 154.59 |
| TodoMVC-Vue | 72.90 | 75.55 | 75.27 |
| TodoMVC-jQuery | 454.94 | 456.61 | 464.91 |
| TodoMVC-Preact-Complex-DOM | 41.42 | 43.33 | 42.44 |
| TodoMVC-Svelte-Complex-DOM | 35.22 | 34.87 | 35.74 |
| TodoMVC-Lit-Complex-DOM | 45.53 | 46.75 | 46.51 |
| NewsSite-Next | 243.91 | 241.09 | 243.40 |
| NewsSite-Nuxt | 182.46 | 191.82 | 193.06 |
| Editor-CodeMirror | 56.68 | 53.32 | 55.71 |
| Editor-TipTap | 192.15 | 193.26 | 196.00 |
| Charts-observable-plot | 183.52 | 163.17 | 162.72 |
| Charts-chartjs | 146.18 | 141.33 | 143.59 |
| React-Stockcharts-SVG | 310.73 | 307.39 | 319.41 |
| Perf-Dashboard | 157.58 | 156.95 | 156.12 |

## Separate page checks

The PR and trial rendered three identical JPEG captures with the same 508 image boxes and hit targets. The table gives median milliseconds from 288 independent processes. Paired changes are geometric means of the time ratios, with lower times faster. The approximate 95% intervals compare the trial with the PR using log ratios grouped by each randomized order and its reverse.

| Task | Preview 14 | PR on 23 | Six bits | vs 14 | vs PR | Approx. 95% vs PR | Wins vs PR |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | 179.073 | 168.503 | 172.077 | -3.68% | +0.67% | -1.01% to +2.38% | 26/60 |
| Cold pricing call | 5.940 | 5.870 | 5.850 | -0.65% | -0.16% | -5.51% to +5.50% | 29/60 |
| Warmed calls | 39.205 | 33.270 | 33.575 | -16.23% | +0.18% | -3.24% to +3.71% | 23/60 |
| Report load | 93.018 | 90.679 | 87.005 | -4.82% | -2.91% | -5.83% to +0.11% | 22/36 |
| Aggregation | 29.645 | 24.220 | 23.895 | -20.90% | -2.41% | -5.38% to +0.65% | 23/36 |

## Executable hashes

- Preview 14 used SHA-256 `9ff8dc8ae1bbf8c82f3b30469c4b39287e358ce1108c365bfb4eadf9a6dae6a5`.
- Six-bit tags used SHA-256 `fc5f1ae400b591d4bb86db3fb5b1d5209d1f1e42fc08197cc14116048585f62d`.
- PR on Preview 23 used SHA-256 `1b9ae5bc080047e227d0e4db5e06a40067706e55e687ee732f6ebe78bc1fddde`.
