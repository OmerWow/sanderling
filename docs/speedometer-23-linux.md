# Speedometer 3.1 on Linux x64

The [Linux VM](https://github.com/sanderlingbrowser/sanderling/actions/runs/52825187429) ran all six orders of [Preview 14](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.14) (P), [Preview 23](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.23) (R) and the [PR on Preview 23](https://github.com/sanderlingbrowser/sanderling/tree/f4be6d136c8759e46077047a65c9ca80095279c8) (J). Its 4 virtual CPUs used Intel(R) Xeon(R) 6975P-C. Each session had a visible 1280 × 900 viewport at scale 1 on Xvfb with Mesa. The browser started fresh with the same filter lists each time.

The first two executables came from published archives. The [third](https://github.com/sanderlingbrowser/sanderling/actions/runs/52821884974) used the preview profile and the repository’s shared compiler record. The build job verified the text section byte for byte before and after removing symbols. The difference between J and R includes any packaging, compiler and linker differences. These numbers are separate from the Windows comparisons.

Recalculation of all 10,440 [Speedometer 3.1](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) actions matched every reported score. Each score is the mean of the full ten iterations. The paired change is the geometric mean of the within-round score ratios. The approximate 95% intervals use six paired log ratios on one VM.

| Round | Order | Preview 14 | Preview 23 | PR on Preview 23 |
| ---: | --- | ---: | ---: | ---: |
| 1 | PRJ | 8.03915 | 7.94589 | 7.87062 |
| 2 | JRP | 7.97034 | 7.83861 | 7.84065 |
| 3 | RJP | 7.72588 | 7.75207 | 7.78424 |
| 4 | PJR | 7.85780 | 7.59652 | 7.84165 |
| 5 | JPR | 7.71518 | 7.52164 | 7.61036 |
| 6 | RPJ | 7.85700 | 7.78199 | 7.91015 |
| Median |  | 7.85740 | 7.76703 | 7.84115 |

| Comparison | Score change | Approx. 95% interval | Wins |
| --- | ---: | ---: | ---: |
| Preview 23 vs Preview 14 | -1.55% | -2.88% to -0.20% | 1/6 |
| PR on Preview 23 vs Preview 14 | -0.65% | -1.92% to +0.64% | 2/6 |
| PR on Preview 23 vs Preview 23 | +0.92% | -0.59% to +2.44% | 5/6 |

The PR would need 3.83× its measured median to reach 30 on this VM. [Session CSV](speedometer-23-linux.csv)

## Suite medians in milliseconds

Each entry covers 60 iterations for one executable. Lower times are faster.

| Suite | Preview 14 | Preview 23 | PR on Preview 23 |
| --- | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 125.84 | 129.77 | 132.83 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 125.03 | 127.45 | 128.91 |
| TodoMVC-WebComponents | 42.89 | 42.89 | 41.56 |
| TodoMVC-React-Complex-DOM | 166.44 | 167.22 | 166.54 |
| TodoMVC-React-Redux | 185.35 | 196.64 | 190.55 |
| TodoMVC-Backbone | 96.85 | 99.38 | 97.24 |
| TodoMVC-Angular-Complex-DOM | 157.29 | 161.56 | 159.56 |
| TodoMVC-Vue | 75.78 | 78.21 | 76.86 |
| TodoMVC-jQuery | 463.74 | 470.23 | 475.34 |
| TodoMVC-Preact-Complex-DOM | 43.38 | 43.64 | 44.02 |
| TodoMVC-Svelte-Complex-DOM | 37.31 | 37.00 | 36.86 |
| TodoMVC-Lit-Complex-DOM | 47.96 | 49.99 | 49.12 |
| NewsSite-Next | 252.00 | 256.19 | 252.53 |
| NewsSite-Nuxt | 194.76 | 199.15 | 195.53 |
| Editor-CodeMirror | 53.30 | 57.88 | 58.20 |
| Editor-TipTap | 194.02 | 196.41 | 199.10 |
| Charts-observable-plot | 186.21 | 168.19 | 165.48 |
| Charts-chartjs | 148.19 | 143.94 | 144.05 |
| React-Stockcharts-SVG | 324.67 | 327.77 | 323.27 |
| Perf-Dashboard | 161.69 | 162.69 | 162.34 |

## Executable hashes

- Preview 14 used SHA-256 `9ff8dc8ae1bbf8c82f3b30469c4b39287e358ce1108c365bfb4eadf9a6dae6a5`.
- Preview 23 used SHA-256 `bd904f75ba31c6380b5aa270880f0f6297a175bd2b7da692442d82d80c74d3d2`.
- PR on Preview 23 used SHA-256 `1b9ae5bc080047e227d0e4db5e06a40067706e55e687ee732f6ebe78bc1fddde`.
