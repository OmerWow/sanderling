# Preview 22 on Speedometer 3.1

The build from [PR 9](https://github.com/sanderlingbrowser/sanderling/pull/9) scored **7.73% higher than Preview 14** across eight Windows VMs. It won all 32 matched rounds. This comparison includes work shipped upstream. The highest median was 6.779. The target of 30 would require a further 4.43× improvement on that VM.

[Preview 22](https://github.com/sanderlingbrowser/sanderling/tree/5cfb2b7cc941ca7771a5de727ad094906b933168) already includes the Windows compiler profile. The remaining runtime change in [the PR](https://github.com/sanderlingbrowser/sanderling/commit/e1de3a4ff8606faebd056083de5b9434bb12655f) covers J8 scheduling and inlining. The PR scored 0.92% above stock Preview 22 across two VMs, winning five of eight rounds. The individual estimates were +2.22% and −0.35%, leaving the size of that effect uncertain.

## Paired results

| VM | Preview 14 | PR on 22 | Paired gain | Wins |
| --- | ---: | ---: | ---: | ---: |
| [Original](https://github.com/sanderlingbrowser/sanderling/actions/runs/52717163888) | 4.685 | 5.139 | +10.46% | 4/4 |
| [Swapped](https://github.com/sanderlingbrowser/sanderling/actions/runs/52728314889) | 6.172 | 6.585 | +6.55% | 4/4 |
| [Property helpers](https://github.com/sanderlingbrowser/sanderling/actions/runs/52737073320) | 6.107 | 6.611 | +7.80% | 4/4 |
| [Profile training](https://github.com/sanderlingbrowser/sanderling/actions/runs/52739524979) | 5.967 | 6.350 | +6.94% | 4/4 |
| [Clip trees](https://github.com/sanderlingbrowser/sanderling/actions/runs/52751062889) | 4.843 | 5.202 | +7.19% | 4/4 |
| [J8 transitions](https://github.com/sanderlingbrowser/sanderling/actions/runs/52752568753) | 4.515 | 4.883 | +8.82% | 4/4 |
| [J8 entry and return](https://github.com/sanderlingbrowser/sanderling/actions/runs/52766310479) | 6.354 | 6.779 | +7.09% | 4/4 |
| [SVG keys](https://github.com/sanderlingbrowser/sanderling/actions/runs/52787773760) | 6.073 | 6.550 | +7.07% | 4/4 |

All 8 runs used the same Preview 14 and PR binaries, checked by SHA-256. Scores were reconstructed from all 74,240 measured actions across the 128 sessions, including the other two builds in each experiment. Only the paired Preview 14 and PR sessions contribute to the combined gain. Compare scores within a row because VM speeds vary.

Each job used the [unmodified Speedometer 3.1 release](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) with a visible 850 × 650 CSS viewport at scale 1, Mesa software rendering and a fresh process and profile per session. Each binary ran once in every position. The table shows medians of four sessions. Score changes use the geometric mean of the ratios within each round. The second VM exchanged the two Preview 22 builds in the schedule.

## Follow-up experiments

| Variant | vs Preview 14 | vs PR 9 | Wins vs PR 9 |
| --- | ---: | ---: | ---: |
| [Register wrapper](https://github.com/sanderlingbrowser/sanderling/actions/runs/52737073320) | +7.69% | -0.10% | 2/4 |
| [Direct helper](https://github.com/sanderlingbrowser/sanderling/actions/runs/52737073320) | +7.30% | -0.46% | 1/4 |
| [Fresh sparse profile](https://github.com/sanderlingbrowser/sanderling/actions/runs/52739524979) | +6.93% | -0.01% | 3/4 |
| [Fresh full profile](https://github.com/sanderlingbrowser/sanderling/actions/runs/52739524979) | +5.44% | -1.41% | 0/4 |
| [Ordered walk](https://github.com/sanderlingbrowser/sanderling/actions/runs/52751062889) | +7.69% | +0.46% | 3/4 |
| [Grouped walk](https://github.com/sanderlingbrowser/sanderling/actions/runs/52751062889) | +7.27% | +0.08% | 3/4 |
| [Full name](https://github.com/sanderlingbrowser/sanderling/actions/runs/52752568753) | +6.65% | -1.99% | 1/4 |
| [Short name](https://github.com/sanderlingbrowser/sanderling/actions/runs/52752568753) | +8.32% | -0.45% | 1/4 |
| [Prepared entry](https://github.com/sanderlingbrowser/sanderling/actions/runs/52766310479) | +6.44% | -0.61% | 1/4 |
| [Direct return value](https://github.com/sanderlingbrowser/sanderling/actions/runs/52766310479) | +7.13% | +0.04% | 2/4 |
| [Shared image keys](https://github.com/sanderlingbrowser/sanderling/actions/runs/52787773760) | +7.15% | +0.07% | 1/4 |
| [Early request](https://github.com/sanderlingbrowser/sanderling/actions/runs/52787773760) | +7.57% | +0.47% | 3/4 |

Each follow-up used one VM. These measurements do not establish a repeatable improvement over the current PR. The benchmark branch keeps each trial in its history and returns to the PR runtime at this checkpoint.

- **Property reads.** The [compiler measurements](https://github.com/sanderlingbrowser/sanderling/actions/runs/52736187362) showed smaller generated functions with page-specific assumptions off. The native helpers gave no overall speedup in the browser.
- **Profile training.** [Independent navigation and interaction pages](https://github.com/sanderlingbrowser/sanderling/actions/runs/52739167423) supplied the counters. Retaining zero-count functions reduced executable size by 14.21% relative to the fresh sparse build. It lost all four comparisons with the PR. Speedometer data were excluded from training.
- **Clip trees.** The [browser process counters](https://github.com/sanderlingbrowser/sanderling/actions/runs/52749802646) motivated a parent walk using the index order of clip nodes, similar to the [ordered intersection in petgraph](https://github.com/petgraph/petgraph/blob/master/crates/petgraph/src/algo/dominators.rs). The second variant grouped repeated nodes. Both matched the reference for 322,560 node pairs. Three frames of a nested clipping scene matched the PR at every RGB pixel, 1,020 hit targets and 132 geometry records on this VM.
- **Property transitions.** Inspired by [V8 hidden classes](https://v8.dev/docs/hidden-classes), both variants kept a single weak transition directly in the shape side record. The short-name version used a table for names longer than five bytes. The [isolated measurements](https://github.com/sanderlingbrowser/sanderling/actions/runs/52751783340) showed about 55% less time to create new shape chains. Both variants lost three of four browser rounds to the PR.
- **J8 calls.** The [first build](https://github.com/sanderlingbrowser/sanderling/commit/f77ed4e96375cb77048719c149b2b8c3d55dc06a) carried the selected function data into the machine code. The [second](https://github.com/sanderlingbrowser/sanderling/commit/4899ef828f48cd829491e12c649f189de714741c) passed the live return value to the helper. Its report aggregation time rose 4.86% against the PR, with a paired 95% interval from −0.19% to +10.17%. The [full results](speedometer-22-calls.md) include each session, both tests and all application comparisons.
- **SVG keys.** The [Mac samples](speedometer-22-mac-trace.md) showed the script thread waiting for Paint to issue keys. On Windows, the [shared and early allocation trials](speedometer-22-images.md) matched the PR at every pixel in three frames with 508 image placements. Their score intervals include zero change. With early allocation, pricing load took 7.63% longer and aggregation took 4.64% longer than on the PR. These estimates are uncertain too.

## Application checks

Across eight Windows VMs all 1,536 application navigations returned the expected results. The table compares PR 9 with the reference builds using geometric means of matched time ratios. Negative changes mean less time elapsed.

| Workload | vs Preview 14 | Wins | vs Preview 11 | Wins | vs earlier PR | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | -43.89% | 151/160 | -43.17% | 147/160 | -9.22% | 123/160 |
| Cold pricing call | -8.68% | 136/160 | -7.49% | 137/160 | -3.94% | 131/160 |
| Warmed pricing calls | -20.71% | 160/160 | -20.25% | 160/160 | -2.70% | 131/160 |
| Report load | -25.60% | 89/96 | -22.83% | 91/96 | -8.24% | 73/96 |
| Aggregation | -25.21% | 96/96 | -25.32% | 96/96 | -5.22% | 72/96 |

## Packaged releases

The [Linux and macOS comparisons](platforms-22.md) used the published Preview 14 and Preview 22 packages. Their scores are separate from the Windows data. Run `python tools/review_platforms.py` to check those session means and order.

The [Mac comparison with PR 9](speedometer-22-mac.md) rechecks eight completed sessions that the job rejected after comparing the benchmark and fixture window heights. Both window sizes were stable within their own tests. The queued wake experiment gained 7.21% overall. However, 11 of 12 TodoMVC suites took longer. It affects the visible automation window only.

## Reproducing the arithmetic

Run `python tools/review_speedometer.py` from the repository root. The [session CSV](speedometer-22.csv) retains each of the 1,280 iteration scores, executable digests, round positions and GitHub run IDs. The script verifies rotations and session means before computing paired changes. A CSV records the scored output only. The individual jobs also uploaded raw action times with limited retention.

In the CSV, `inline22` denotes the PR on Preview 22. The names `inline21` and `stock22` identify the older PR build and the stock release build. The other trials use slots B and C respectively for the two rows in each experiment above.
