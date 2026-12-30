# Sanderling releases on GitHub VMs

Each row compares [Preview 14](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.14) with [Preview 22](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.22) on a single VM. All four sessions ran the same unmodified [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) with a visible window. A fresh process ran each session. The order was 14, 22, 22, 14. Scores use the mean of ten iterations within each session. Changes use geometric means of paired ratios. Higher scores are faster.

Two rounds give an initial estimate on each VM. Differences across machines include the CPU, operating system, graphics and display. These are packaged release comparisons. They do not measure a change in PR 9.

| VM | Preview 14 median | Preview 22 median | Paired change | Wins | Factor to 30 from 22 |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Linux x64](https://github.com/sanderlingbrowser/sanderling/actions/runs/52765462853/job/163316597186) | 8.0594 | 8.1832 | +1.54% | 2/2 | 3.67× |
| [macOS arm64](https://github.com/sanderlingbrowser/sanderling/actions/runs/52765306006/job/163316075350) | 2.9696 | 3.8026 | +28.13% | 2/2 | 7.89× |

Recalculated 4,640 action totals, all suite and iteration scores and all displayed results. Both release package hashes, per-session executable hashes, names and order of all 58 actions and 20 suites, and the fixed viewport were checked for each VM.

[Session scores and iteration data](platforms-22.csv)

On the Mac, [selecting a chart range](https://github.com/WebKit/Speedometer/blob/1386415be8fef2f6b6bbdbe1828872471c5d802a/resources/tests.mjs#L1020-L1034) took a median of 5,024 ms of synchronous time in Preview 22. The 20 observations ranged from 439 to 12,325 ms. The action dispatches mouse events and services animation callbacks. The measurements alone cannot tell which operation or VM condition caused the delay.

## Linux x64

Intel(R) Xeon(R) 6975P-C with 4 virtual CPUs. The viewport was 1280 × 900 at scale 1. VM image 20261129.29.1.

| Round | Preview 14 | Preview 22 | Change |
| --- | ---: | ---: | ---: |
| 1 | 8.12254 | 8.19043 | +0.84% |
| 2 | 7.99617 | 8.17598 | +2.25% |

The Linux job used a virtual X11 display with Mesa. Both releases logged the same DRI3 device warning. The [earlier attempt](https://github.com/sanderlingbrowser/sanderling/actions/runs/52765306006/job/163316074826) lacked the browser’s graphics libraries and produced no measurements.

Suite times in milliseconds are medians of 20 iterations per release. The component medians may not sum to the median total. Lower times are faster.

| Suite | 14 sync | 14 async | 14 total | 22 sync | 22 async | 22 total | Time change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 101.67 | 15.11 | 117.35 | 107.22 | 15.37 | 122.95 | +4.77% |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 96.67 | 20.32 | 120.25 | 101.11 | 20.22 | 121.16 | +0.76% |
| TodoMVC-WebComponents | 27.46 | 14.71 | 41.41 | 26.57 | 14.46 | 41.66 | +0.60% |
| TodoMVC-React-Complex-DOM | 132.92 | 24.34 | 156.64 | 130.44 | 23.83 | 154.02 | -1.68% |
| TodoMVC-React-Redux | 170.04 | 12.99 | 182.78 | 169.66 | 12.45 | 182.34 | -0.24% |
| TodoMVC-Backbone | 67.52 | 26.73 | 94.28 | 67.09 | 26.53 | 93.76 | -0.55% |
| TodoMVC-Angular-Complex-DOM | 129.24 | 22.06 | 150.84 | 129.62 | 20.48 | 150.16 | -0.45% |
| TodoMVC-Vue | 23.83 | 49.95 | 74.26 | 24.72 | 50.27 | 74.31 | +0.06% |
| TodoMVC-jQuery | 440.98 | 13.59 | 454.24 | 439.53 | 13.30 | 452.88 | -0.30% |
| TodoMVC-Preact-Complex-DOM | 6.02 | 36.65 | 42.64 | 5.84 | 36.20 | 41.84 | -1.89% |
| TodoMVC-Svelte-Complex-DOM | 4.84 | 32.24 | 36.92 | 4.76 | 30.40 | 35.97 | -2.56% |
| TodoMVC-Lit-Complex-DOM | 7.69 | 38.24 | 45.96 | 7.77 | 37.82 | 45.64 | -0.69% |
| NewsSite-Next | 126.55 | 113.01 | 237.55 | 126.14 | 110.14 | 233.98 | -1.50% |
| NewsSite-Nuxt | 65.77 | 119.64 | 184.63 | 66.43 | 119.66 | 187.08 | +1.33% |
| Editor-CodeMirror | 42.79 | 10.76 | 53.34 | 40.15 | 10.95 | 51.58 | -3.29% |
| Editor-TipTap | 154.67 | 32.48 | 188.66 | 160.91 | 32.83 | 193.30 | +2.46% |
| Charts-observable-plot | 107.62 | 73.82 | 184.09 | 106.89 | 54.32 | 160.47 | -12.83% |
| Charts-chartjs | 111.46 | 31.10 | 142.64 | 110.92 | 28.47 | 138.60 | -2.83% |
| React-Stockcharts-SVG | 215.68 | 98.67 | 314.15 | 210.58 | 102.36 | 311.83 | -0.74% |
| Perf-Dashboard | 150.42 | 3.38 | 153.80 | 149.27 | 3.30 | 152.75 | -0.69% |

- Preview 14 executable SHA-256 `9ff8dc8ae1bbf8c82f3b30469c4b39287e358ce1108c365bfb4eadf9a6dae6a5`
- Preview 22 executable SHA-256 `240ddad0e2b48a4e666366c5331e4aff761925fb39ec0f63cb217247ee694f04`
- linux-22-packages.zip SHA-256 `be3971f89aa9fab92b7c6eaba698d1a206109a817cfe61de1856c40b006ac98f`

## macOS arm64

Apple M1 (Virtual) with 3 virtual CPUs. The viewport was 1024 × 653 at scale 1. VM image 20261215.0602.1.

| Round | Preview 14 | Preview 22 | Change |
| --- | ---: | ---: | ---: |
| 1 | 3.08068 | 3.84828 | +24.92% |
| 2 | 2.85854 | 3.75697 | +31.43% |

The Mac VM returned no display hardware details from system_profiler. All four scored sessions reported the same viewport and scale from the page. On a [separate VM](https://github.com/sanderlingbrowser/sanderling/actions/runs/52770201310) a window check saw different heights. It contributed no scores.

Suite times in milliseconds are medians of 20 iterations per release. The component medians may not sum to the median total. Lower times are faster.

| Suite | 14 sync | 14 async | 14 total | 22 sync | 22 async | 22 total | Time change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 175.92 | 32.89 | 211.48 | 166.19 | 24.51 | 195.11 | -7.74% |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 180.06 | 47.73 | 223.04 | 142.36 | 28.39 | 174.36 | -21.82% |
| TodoMVC-WebComponents | 38.72 | 20.60 | 57.82 | 33.22 | 17.03 | 49.00 | -15.24% |
| TodoMVC-React-Complex-DOM | 227.91 | 51.78 | 299.35 | 187.70 | 33.40 | 224.50 | -25.00% |
| TodoMVC-React-Redux | 348.78 | 30.82 | 402.93 | 240.55 | 30.11 | 276.31 | -31.43% |
| TodoMVC-Backbone | 101.74 | 42.64 | 141.42 | 82.52 | 30.80 | 118.42 | -16.26% |
| TodoMVC-Angular-Complex-DOM | 220.91 | 44.39 | 270.58 | 194.81 | 30.77 | 225.67 | -16.60% |
| TodoMVC-Vue | 29.56 | 78.36 | 104.59 | 31.36 | 67.00 | 98.85 | -5.49% |
| TodoMVC-jQuery | 795.68 | 36.24 | 865.59 | 876.10 | 26.67 | 897.82 | +3.72% |
| TodoMVC-Preact-Complex-DOM | 11.57 | 62.61 | 77.65 | 8.12 | 45.61 | 53.23 | -31.45% |
| TodoMVC-Svelte-Complex-DOM | 8.28 | 38.52 | 46.98 | 7.88 | 42.48 | 50.53 | +7.54% |
| TodoMVC-Lit-Complex-DOM | 16.65 | 83.47 | 97.60 | 13.21 | 59.65 | 72.38 | -25.84% |
| NewsSite-Next | 214.10 | 1687.83 | 2035.05 | 153.86 | 1545.00 | 1751.68 | -13.92% |
| NewsSite-Nuxt | 85.75 | 1977.77 | 2114.68 | 65.18 | 1620.85 | 1693.15 | -19.93% |
| Editor-CodeMirror | 88.12 | 22.97 | 113.29 | 69.54 | 13.96 | 88.74 | -21.67% |
| Editor-TipTap | 313.67 | 60.61 | 375.52 | 297.00 | 57.09 | 354.09 | -5.71% |
| Charts-observable-plot | 230.92 | 401.07 | 686.85 | 156.26 | 260.60 | 402.43 | -41.41% |
| Charts-chartjs | 1312.76 | 50.30 | 1355.21 | 455.82 | 43.70 | 488.10 | -63.98% |
| React-Stockcharts-SVG | 782.81 | 474.32 | 1357.91 | 486.82 | 418.00 | 934.45 | -31.18% |
| Perf-Dashboard | 6399.87 | 9.48 | 6409.18 | 5155.53 | 7.07 | 5165.78 | -19.40% |

- Preview 14 executable SHA-256 `3f8b37dd13a5e5fca7912b5a3ffb3aa83746b53783bf8f87232637fe26a0ce71`
- Preview 22 executable SHA-256 `7e594d88c5539dc910f7c45391fbbcae61c5549592895ef565dc4870b507d517`
- mac-22-packages.zip SHA-256 `96232bea328a9f95bd85d66318c542173fe79380d24da45d20e27707f3a6f968`
