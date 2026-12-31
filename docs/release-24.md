# Speedometer 3.1 on Sanderling Preview 24

The [depth and size build](https://github.com/sanderlingbrowser/sanderling/tree/c249297b8d637d314845118122cd288f456b7b40) beat the [published Preview 24 browser](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.24) in all eight rounds on each VM. The paired gain was **1.64% on Linux** and **1.27% on Windows**. The fastest median on those two VMs was 5.523. Reaching 30 would take another 5.43× on that host.

I kept the scheduling experiment on the benchmark branch. Its incremental Windows result against the PR control was +0.36% (−0.86% to +1.60%). Cold pricing calls took 5.57% longer on the first Linux VM. The three other Linux hosts did not reproduce the slowdown. First-call performance remains uncertain.

## Scores

The [PR control](https://github.com/sanderlingbrowser/sanderling/tree/71d1bd33a7a7e851b04455241156617773f892ce) applies the inlining code from [PR 9](https://github.com/sanderlingbrowser/sanderling/pull/9) to [Preview 24 main](https://github.com/sanderlingbrowser/sanderling/tree/9bdf1f256622d2e31a2716099c3ad9a63a48e455). It isolates the effect of changing how J8 schedules recompilations. The [published PR head](https://github.com/sanderlingbrowser/sanderling/tree/e1de3a4ff8606faebd056083de5b9434bb12655f) still uses an older browser base.

[Depth](https://github.com/sanderlingbrowser/sanderling/commit/25ef581bca5b00436a11fe0af87cca13be165e2c) gives the running function full credit for a stack sample, its caller half and the next caller one quarter. [Depth and size](https://github.com/sanderlingbrowser/sanderling/commit/c249297b8d637d314845118122cd288f456b7b40) also requires an extra observation interval per 128 bytecode instructions, capped at four intervals in total. Both include the inlining change. Initial compilation follows the same policy as the PR control.

| Host | Candidate | Release median | Candidate median | Paired change vs release | Approx. 95% interval | Wins |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| [Linux](linux-tier24.md) | PR control | 5.432 | 5.431 | −0.02% | −0.65% to +0.61% | 4/8 |
| Linux | Depth | 5.432 | 5.442 | +0.59% | −0.25% to +1.44% | 5/8 |
| Linux | Depth and size | 5.432 | 5.523 | +1.64% | +0.66% to +2.63% | 8/8 |
| [Windows](windows-tier24.md) | PR control | 5.018 | 5.052 | +0.91% | −0.12% to +1.95% | 7/8 |
| Windows | Depth | 5.018 | 5.038 | +0.39% | −0.24% to +1.02% | 5/8 |
| Windows | Depth and size | 5.018 | 5.086 | +1.27% | +0.63% to +1.91% | 8/8 |

Score changes are geometric means of paired ratios within rounds. Dividing the two medians generally gives a different result. Each platform ran two blocks of four rounds, balanced for starting position and for the browser immediately preceding each build within a round. Intervals use paired log ratios and a Student t critical value. They describe these runs on one host per platform.

Against the PR control, depth and size gained 1.66% on Linux (+1.05% to +2.28%, 8/8) and 0.36% on Windows (5/8). Against depth alone, the size adjustment gained 1.04% on Linux and 0.88% on Windows. The largest time reductions occurred in the two React TodoMVC suites. On Windows, Lit and ES6 Webpack took 2.91% and 2.85% longer than the PR control.

## The same binaries on several Linux VMs

The depth and size build beat Preview 24 in **23 of 24** matched rounds across three hosts. Its paired score gain ranged from 1.27% to 3.52%. The fastest median was 7.976 on the EPYC 9V45 against 7.638 for the release on that host. Reaching 30 there would take a further 3.76× increase.

The [first Linux comparison](linux-tier24.md), [cache experiment](linux-paths24.md) and [interpreter experiment](linux-dispatch24.md) all included the same release executable and the same depth and size executable. A [fourth VM](linux-repeat24.md) ran only the page tests. The additional changes to instruction coverage, property reads and call recording showed no clear benefit over depth and size. The results below exclude those variants.

| Measure | VMs | Change vs release | Approx. 95% across VMs | Faster rounds |
| --- | ---: | ---: | ---: | ---: |
| Speedometer 3.1 | 3 | +2.14% | -0.81% to +5.17% | 23/24 |
| Pricing load | 4 | -3.36% | -4.37% to -2.34% | 219/300 |
| Cold pricing call | 4 | -0.35% | -6.46% to +6.15% | 149/300 |
| Warmed calls | 4 | -14.64% | -18.98% to -10.07% | 278/300 |
| Report load | 4 | +0.71% | -2.84% to +4.39% | 89/180 |
| Aggregation | 4 | -0.37% | -3.19% to +2.53% | 88/180 |

Higher is better for Speedometer. All other rows measure elapsed time, where lower is better. Each VM contributes its average log ratio for matched rounds. The change gives each VM equal weight and converts the mean back to a percentage. The intervals use Student’s t with the hosts as observations. With only three or four machines they are imprecise. Faster rounds count individual pairs, so the longer page replication contributes more pairs to that column.

Pricing loads and warmed calls took less time on every Linux VM. The figures still allow for a regression in cold pricing calls or report performance. The Windows comparison above used a different platform and viewport and is reported separately.

## Separate page timings

Negative numbers mean less time. The main tests ran 60 pricing rounds and 36 report rounds per platform. Each round visited a page in a fresh browser process for each of the four builds. Two successive rounds used opposite orders. The page time covers the whole navigation, including the calls that the fixture makes before setting its title. The cold measurement times the first call. The warmed measurement times eight calls following twelve additional warmups.

| Depth and size vs | Pricing load | Cold pricing call | Warmed calls | Report load | Aggregation |
| --- | ---: | ---: | ---: | ---: | ---: |
| Linux release | −2.64% | +5.57% | −18.13% | +0.55% | +0.28% |
| Linux PR control | +0.51% | +3.56% | +0.19% | +0.62% | +0.18% |
| Windows release | −13.39% | −0.55% | −15.62% | +1.03% | −1.80% |
| Windows PR control | −3.13% | −0.43% | +0.77% | +0.61% | −1.52% |
| Second Linux VM, release | −4.03% | −1.06% | −11.94% | +0.69% | −0.66% |
| Second Linux VM, PR control | −0.23% | −1.61% | −1.63% | +0.12% | +0.65% |

The PR control alone cut warmed pricing time by 18.29% on Linux and 16.26% on Windows relative to the release. Neither main run established a further warmed improvement from scheduling. The main Linux run measured a median first call of 8.615 ms for the published browser and 8.960 ms for depth and size. Its paired change had an interval of +1.39% to +9.91%. On Windows the corresponding interval was −5.32% to +4.45%.

The [replication on an Intel Xeon 6975P-C](linux-repeat24.md) ran every order of these same four executables five times for pricing and three times for reports. Cold calls took 1.06% less time than the release (−4.63% to +2.65%). Pricing loads and warmed calls improved again. None of the three hosts established a clear change in report load or aggregation time for the combined candidate against the release.

## Time by suite

Each cell compares the depth and size build with its indicated baseline. Lower times are better. For each suite the calculation takes the geometric mean of all ten iteration times in a session and then the geometric mean of the eight paired ratios. The official score uses the mean of iteration scores. These exploratory comparisons have no adjustment for selecting among 20 suites.

[Linux timings](linux-tier24-suites.csv) · [Windows timings](windows-tier24-suites.csv)

| Suite | Linux vs release | Linux vs PR control | Windows vs release | Windows vs PR control |
| --- | ---: | ---: | ---: | ---: |
| TodoMVC-JavaScript-ES5 | +0.38% | +0.29% | +0.53% | +1.48% |
| TodoMVC-JavaScript-ES6-Webpack-Complex-DOM | -1.29% | -0.09% | +0.29% | +2.85% |
| TodoMVC-WebComponents | +0.06% | +0.27% | -1.71% | +1.34% |
| TodoMVC-React-Complex-DOM | -9.22% | -9.43% | -7.43% | -5.85% |
| TodoMVC-React-Redux | -7.89% | -7.97% | -7.00% | -5.59% |
| TodoMVC-Backbone | -0.82% | -1.45% | -0.01% | -0.10% |
| TodoMVC-Angular-Complex-DOM | +0.60% | +1.26% | -1.92% | -0.03% |
| TodoMVC-Vue | +1.23% | +0.76% | +1.47% | +1.87% |
| TodoMVC-jQuery | -0.27% | -0.25% | +0.16% | -0.26% |
| TodoMVC-Preact-Complex-DOM | +0.50% | +1.08% | +0.18% | -0.30% |
| TodoMVC-Svelte-Complex-DOM | -0.27% | -1.36% | +0.15% | +1.36% |
| TodoMVC-Lit-Complex-DOM | +1.47% | +0.83% | +0.76% | +2.91% |
| NewsSite-Next | -0.75% | -0.60% | -0.51% | +0.78% |
| NewsSite-Nuxt | -3.18% | -3.15% | -1.74% | -1.05% |
| Editor-CodeMirror | -4.29% | -4.51% | -3.46% | -2.65% |
| Editor-TipTap | +0.52% | -0.02% | +0.77% | +0.82% |
| Charts-observable-plot | -0.59% | -0.44% | +0.25% | -0.69% |
| Charts-chartjs | -2.58% | -0.97% | -0.77% | -0.63% |
| React-Stockcharts-SVG | -3.90% | -4.04% | -3.96% | -4.06% |
| Perf-Dashboard | -0.76% | -0.39% | +1.11% | +1.51% |

## Checks and limits

- The [input job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52862756719) checked GitHub’s latest release, tag commit, package sizes and SHA-256 digests, then hashed the Linux and Windows executables. All builds used the same lists and extension resources from their platform package. The only runtime file changed from Preview 24 in the three source builds was `js/crates/j8executor/src/machine.rs`. The profile archives, manifests and lockfile matched the release.
- The [Linux builds](https://github.com/sanderlingbrowser/sanderling/actions/runs/52862539982) and [Windows builds](https://github.com/sanderlingbrowser/sanderling/actions/runs/52862540242) passed 41 enabled J8 Rust tests apiece, with two ignored each. All four browsers per host passed JavaScript and DOM checks. Geometry, state, hit targets and image captures matched across builds within each host. Windows used RGB PNG for the three mixed image stages. Linux and the fragment checks used JPEG, which can hide small differences.
- The [Linux job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52865707631) used an Intel Xeon Platinum 8370C at 1280 × 900. The [Windows job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52867013891) used an AMD EPYC 7763 at 850 × 650. Both used software graphics, visible windows and fresh profiles at scale 1. Absolute scores across hosts or releases are not directly comparable. The earlier [Preview 23 comparison](https://github.com/sanderlingbrowser/sanderling/blob/68b9a9d692215e329351ffcbd47abc2df1d05bf0/docs/release-23.md) used different VMs.
- All 128 scored sessions, including the two follow-up studies, used the [unmodified Speedometer 3.1 release](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). The raw results reproduced the displayed scores from 74,240 actions in 1,280 iterations of all 20 suites. All 2,304 additional navigations returned the expected pricing and report values. None of the separate page timings entered a Speedometer score.
- In a [separate compiler experiment](https://github.com/sanderlingbrowser/sanderling/actions/runs/52862622606), a single register map lookup and a second change to conflict tracking preserved every checked allocation, move, slot count, offset and debug location over 82 inputs in all six orders. Summed allocator time fell by 1.27% and 1.03% respectively against the original. The browser comparisons omit both experiments.

Run `python tools/review_release.py --preview 24` from the repository root to recalculate the tables from the CSV files. The script checks binary identities, the suite totals against each session’s ten iteration scores, browser order and the paired page measurements.
