# Speedometer 3.1 on the macOS VM

**Reanalysis of a failed job.** The [comparison](https://github.com/sanderlingbrowser/sanderling/actions/runs/52796037370) rejected every session because the earlier image fixture used a taller window. The fixture measured 1024 × 656. All eight Speedometer sessions measured 1024 × 653 at scale 1, confirmed by both the browser and the dimensions of every result screenshot. All eight sessions are included.

Each session started a fresh browser in a visible window on one virtual Apple M1 with three CPUs. The two rounds used opposite orders and the [original benchmark](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). Recalculation from the 4,640 actions agreed with the browser’s score in all 8 sessions. The comparison below checks each viewport within its own test.

The [first attempt](https://github.com/sanderlingbrowser/sanderling/actions/runs/52795440813) stopped before scoring. The PR window was 653 pixels tall and both trials were 656. In each frame only the JPEG height field differed. The later comparison opened disposable windows for each app before checking all three frames at the same size. The scoring process started fresh each time.

The three [trial builds](https://github.com/sanderlingbrowser/sanderling/actions/runs/52781592493) share one toolchain, dependency lock and compiler profile. They produced byte-identical JPEGs for three states of a mixed bitmap and SVG fixture. All 508 rectangles and center hit targets matched. This test compares the browser’s encoded screenshots on this VM.

Score changes use the geometric mean of two matched ratios. With two sessions per build, small differences remain uncertain.

| App | First round | Second round | vs Preview 14 | vs PR 9 |
| --- | ---: | ---: | ---: | ---: |
| Preview 14 | 3.14590 | 4.10815 | — | -13.74% |
| PR 9 | 4.20058 | 4.13515 | +15.93% | — |
| Shared image keys | 3.98860 | 3.65011 | +6.14% | -8.45% |
| Queued wake | 4.33704 | 4.60372 | +24.30% | +7.21% |

The wake trial gained 3.25% and 11.33% over the PR in the two rounds. Its median suite time fell 73.91% for Perf-Dashboard and 67.57% for NewsSite-Nuxt. Twelve suites got slower, including 11 of 12 TodoMVC variants. The median time for Vue went up 26.27%. These mixed results and the small sample leave both experiments on the benchmark branch.

The PR itself beat Preview 14 by 33.53% in one round and 0.66% in the other. These measurements include upstream changes to Preview 22. They cannot isolate the J8 patch. No Preview 23 build is included.

The queued wake change is confined to the visible macOS automation window. Shared keys affect inline SVG layout in the engine. The two changes were tested independently. [Session data](speedometer-22-mac.csv) · [Unscored diagnostics](speedometer-22-mac-trace.md)

## Median milliseconds across 20 iterations per app

| Workload | Preview 14 | PR 9 | Shared image keys | Queued wake |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | 196.63 | 166.81 | 179.70 | 163.76 |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | 176.99 | 168.89 | 178.48 | 186.57 |
| TodoMVC-WebComponents | 54.51 | 49.86 | 52.06 | 58.69 |
| TodoMVC-React-Complex-DOM | 202.56 | 197.47 | 219.52 | 208.22 |
| TodoMVC-React-Redux | 252.09 | 243.05 | 243.90 | 299.00 |
| TodoMVC-Backbone | 107.38 | 110.27 | 118.55 | 120.64 |
| TodoMVC-Angular-Complex-DOM | 238.25 | 184.61 | 197.79 | 214.18 |
| TodoMVC-Vue | 91.62 | 85.22 | 95.29 | 107.60 |
| TodoMVC-jQuery | 879.65 | 717.79 | 824.47 | 844.40 |
| TodoMVC-Preact-Complex-DOM | 49.73 | 48.27 | 64.30 | 54.15 |
| TodoMVC-Svelte-Complex-DOM | 41.47 | 41.12 | 49.18 | 45.64 |
| TodoMVC-Lit-Complex-DOM | 68.91 | 63.48 | 78.55 | 77.01 |
| NewsSite-Next | 1832.25 | 1679.02 | 968.45 | 983.93 |
| NewsSite-Nuxt | 1504.14 | 1397.37 | 1766.70 | 453.23 |
| Editor-CodeMirror | 82.65 | 104.05 | 89.57 | 91.38 |
| Editor-TipTap | 292.04 | 302.36 | 350.91 | 405.72 |
| Charts-observable-plot | 657.36 | 505.92 | 412.89 | 505.37 |
| Charts-chartjs | 901.07 | 408.99 | 559.93 | 369.35 |
| React-Stockcharts-SVG | 1013.09 | 887.65 | 636.73 | 682.41 |
| Perf-Dashboard | 5124.79 | 2956.37 | 3776.57 | 771.26 |
| Perf-Dashboard SelectingRange sync only | 4967.59 | 2297.34 | 3578.39 | 585.76 |

## Sources and executable hashes

- [Preview 14](https://github.com/sanderlingbrowser/sanderling/tree/v0.1.0-preview.14) used SHA-256 `3f8b37dd13a5e5fca7912b5a3ffb3aa83746b53783bf8f87232637fe26a0ce71`.
- [PR 9](https://github.com/sanderlingbrowser/sanderling/tree/c02edba219d48136d91387bfb888dd715abd31e7) used SHA-256 `00a69dd34e79b6b2249454e111665a4b350167dfbdf358fa7f41a0a6d51fa196`.
- [Shared image keys](https://github.com/sanderlingbrowser/sanderling/tree/4856cf9d1e89891b9d4175a86fc9e56ed06f9cf3) used SHA-256 `5e9c64e4f523a7ee0d679462bbd3e1eb27708929031936da2270a1dacc3c9a9f`.
- [Queued wake](https://github.com/sanderlingbrowser/sanderling/tree/01cd835dffe4da8c233a8035375c402548518a31) used SHA-256 `2cedc4a085c7b441801090fc374cbb220aa80ab17ade5795d89c8f6bfe50144c`.

## Verification

Run `python tools/review_mac.py` to check the ten iterations per session, the order, the digests and the paired arithmetic. With the original `mac-paired22` artifact extracted, run `python tools/review_mac.py --raw <artifact-folder> <Speedometer-checkout>` to check the failure reason, fixture captures, benchmark windows and raw action totals against the pinned Speedometer release.
