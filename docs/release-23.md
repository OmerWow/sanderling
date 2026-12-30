# J8 on the published Preview 23 binaries

The most promising change on Linux was to delay some recompilations. The [depth and size build](https://github.com/sanderlingbrowser/sanderling/tree/7879bce232a3e8296157be5280b66c34128c941c) scored **+2.61%** against the released browser and **+2.17%** against the same PR build without this change. Its median of 7.925 leaves a 3.79× gap to 30 on this VM. The sample covers eight rounds on one host. The results are exploratory and the intervals do not adjust for multiple trials.

## Comparisons with the release

Each row uses the [official Preview 23 package](https://github.com/sanderlingbrowser/sanderling/releases/tag/v0.1.0-preview.23) for the same platform on the same VM. The source builds all include the original inlining change from [PR 9](https://github.com/sanderlingbrowser/sanderling/pull/9), except for the stock reference. Windows and Linux ran in visible windows at 850 × 650 and 1280 × 900 respectively with software graphics. New browser processes and profiles were used throughout. The release archive and the executable hashes were checked separately.

| VM | Candidate | Release median | Candidate median | Paired change | Approx. 95% interval | Wins |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| [Windows](windows-release23.md) | Published PR on 22 | 6.351 | 6.368 | +0.04% | −4.85% to +5.18% | 2/4 |
| Windows | PR on 23 | 6.351 | 6.192 | −2.50% | −5.94% to +1.08% | 1/4 |
| Windows | Six-bit tags | 6.351 | 6.111 | −2.99% | −7.12% to +1.32% | 0/4 |
| [Linux 1](linux-release23.md) | PR on 23 | 7.800 | 7.802 | +0.78% | −0.87% to +2.45% | 4/6 |
| Linux 1 | Six-bit tags | 7.800 | 7.813 | +0.19% | −2.26% to +2.70% | 4/6 |
| [Linux 2](linux-tier23.md) | Depth | 7.776 | 7.851 | +1.61% | +0.07% to +3.16% | 6/8 |
| Linux 2 | Depth and size | 7.776 | 7.925 | +2.61% | +1.17% to +4.06% | 8/8 |
| [Linux 3](linux-cold23.md) | Later compile | 7.961 | 7.977 | +0.57% | −1.10% to +2.27% | 4/8 |
| Linux 3 | Also shared | 7.961 | 7.959 | +0.09% | −1.68% to +1.90% | 5/8 |

Each change is the geometric mean of the score ratios within rounds. The two medians show absolute performance on that VM. Dividing them will generally give a different number. The detailed reports link to the jobs, iteration records and independent page timings. They also cover the common PR control on each host.

## Changes tested

- The [published PR](https://github.com/sanderlingbrowser/sanderling/tree/e1de3a4ff8606faebd056083de5b9434bb12655f) uses Preview 22. The [PR control on 23](https://github.com/sanderlingbrowser/sanderling/tree/f4be6d136c8759e46077047a65c9ca80095279c8) includes the same J8 inlining code with Preview 23. The [six-bit lookup change](https://github.com/sanderlingbrowser/sanderling/tree/678376be9c309fb2e613e2182031933c812bcca8) filters property names before comparing full strings. It lost all four Windows rounds to the release. On Linux, pricing loads took 1.49% longer than the PR control (interval +0.16% to +2.84%).
- J8 periodically checks the last three frames. [Depth](https://github.com/sanderlingbrowser/sanderling/commit/f6ed9fa68085de8d014ae72546eb94290bd3956f) counts a full sample for the top frame, half for its caller and a quarter for the next caller. A [second change](https://github.com/sanderlingbrowser/sanderling/commit/7879bce232a3e8296157be5280b66c34128c941c) raises the threshold by one interval per 128 bytecode instructions, up to four intervals in all. The initial compilation threshold stays the same. This draws on [JavaScriptCore’s use of compilation cost in tier selection](https://webkit.org/blog/3362/introducing-the-webkit-ftl-jit/).
- [Later compile](https://github.com/sanderlingbrowser/sanderling/commit/253785e2b536992239059f67e4f7f85a327ca503) compiles a limited number of previously unvisited instructions when replacing code for a repeated script. [Also shared](https://github.com/sanderlingbrowser/sanderling/commit/508a30c757a5381600a08c9974403e31e873ba56) includes them in the first reusable compilation. Neither showed a clear improvement. The benchmark branch has dropped these changes.

## Page results

In the depth and size comparison, warmed pricing calls took **12.37% less time** than Preview 23. Relative to the original PR on 23 the change was +0.99% (−3.58% to +5.78%). Pricing loads were 2.87% shorter than Preview 23, with an interval from −5.69% to +0.04%. Cold calls took 4.99% longer (−0.49% to +10.77%). That uncertainty warrants checking other hosts before merging. Report loads took 4.30% less time than the PR control (−8.32% to −0.11%).

The published Windows PR took 30.48% less time to load pricing, 12.52% less time for warmed calls and 4.93% less time for aggregation than Preview 23. These numbers describe the existing PR. The experimental scheduling change has its own comparisons.

## Diagnostics

The [Linux thread diagnostic](https://github.com/sanderlingbrowser/sanderling/actions/runs/52841093007) ran the PR control without the lookup change. Samples from the scheduler were matched to 1,160 synchronous and asynchronous intervals. Across 33.76 seconds of timed actions, script threads used about 31.16 CPU seconds and J8 compilation workers used 27.45 CPU seconds. Work overlaps across cores. Estimates distribute each counter change over the polling interval. The separate native profile covered browser rendering and missed the J8 content process.

The [instrumented J8 run](https://github.com/sanderlingbrowser/sanderling/actions/runs/52842054425) recorded 6,798 compilation requests over a full browser session. Of 6,788 completed jobs, 4,763 were picked up by the requesting function. There were also 16,865 adoptions from cache. The remaining 2,025 jobs took 10.96 seconds of summed worker time. Some reusable results may serve later visits. Times include scheduling delay inside compilation, setup and the diagnostic overhead.

| Reason | Completed jobs | Adopted by requester | Summed compile time |
| --- | ---: | ---: | ---: |
| Newly reached code | 975 | 748 | 13.29 s |
| Type or property misses | 465 | 389 | 4.15 s |
| Periodic stack samples | 984 | 728 | 6.58 s |
| Initial page-local code | 2,422 | 1,799 | 6.61 s |
| Reusable code | 1,942 | 1,099 | 7.97 s |

These two diagnostic jobs started before the baseline change. They used the Preview 23 PR engine with the prior resource bundle. No diagnostic session counts toward any comparison.

## Verification

All 98 scored sessions ran all 20 suites, ten iterations and 580 actions per session in the [unmodified Speedometer 3.1 release](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a). The harness checked the raw durations, each geometric mean and the displayed result. All 960 independent page navigations returned their expected values. The four new J8 builds passed 41 enabled Rust tests apiece, with two ignored per build. The [tier job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52842501296) and [cold block job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52845204343) used the same profile and locked browser dependencies.

Run `python tools/review_release.py` to check the detailed tables, rotations, binary identities and paired page measurements against the CSVs. The tier job’s original win-count format used a fixed denominator of six. The detailed table reports the counts from all eight recorded rounds. Later jobs derive the denominator directly from the data.
