# Speedometer 3.1 on Preview 23

The [six-bit shape change](https://github.com/sanderlingbrowser/sanderling/tree/678376be9c309fb2e613e2182031933c812bcca8) scored **+0.98% against the same J8 build without tags** (10/12 rounds) and **+6.46% against Preview 14** (12/12) across three Windows VMs. Its best Windows median was 6.668. Reaching 30 there would take a further 4.50× improvement.

The approximate 95% intervals from the 12 paired log scores were +0.23% to +1.74% against the untagged build and +5.34% to +7.59% against Preview 14. Those estimates cover the sampled rounds. Only three Windows VMs contributed to each comparison.

**Status** — Experimental. The direct comparison with [PR 9 at e1de3a4](speedometer-23-direct.md) gave a paired +0.09% on Windows. Pricing loads took 5.20% longer and warmed calls took 1.04% longer. Each interval included zero. The data do not establish a net gain over the published PR. The six-bit implementation and its tests remain on the benchmark branch.

In the tables, “PR on 22” and “PR on 23” mean the original [PR 9](https://github.com/sanderlingbrowser/sanderling/pull/9) inlining patch on those releases, before adding property tags. The inlining build on Preview 23 scored **+5.54% against Preview 14** on four Windows VMs and won 16/16 within-round comparisons.

The [test merge](https://github.com/sanderlingbrowser/sanderling/tree/f4be6d136c8759e46077047a65c9ca80095279c8) and [upstream Preview 23](https://github.com/sanderlingbrowser/sanderling/tree/e9e7488a28577ad0c2d98c1590e2c76d0abc3954) have the same dependencies and renderer. Their only engine difference is J8 scheduling and inlining in machine.rs. Against stock Preview 23, the PR scored +1.40% on the first VM and won 2/4 rounds. Its approximate paired 95% interval ran from −1.64% to +4.54%. Upstream changes also contribute to the gain over Preview 14.

## Windows results

| VM | Preview 14 | PR on 22 | Stock 23 | PR on 23 | Four bits | Six bits | PR on 23 vs 14 | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [Stock control](speedometer-23-main.md) | 5.638 | 5.955 | 5.860 | 5.935 | — | — | +5.88% | 4/4 |
| [Tag comparison](speedometer-23-packed.md) | 5.065 | — | — | 5.378 | 5.421 | 5.426 | +6.34% | 4/4 |
| [New order](speedometer-23-rotate.md) | 6.258 | — | — | 6.565 | 6.636 | 6.668 | +4.67% | 4/4 |
| [PR control](speedometer-23-direct.md) | 4.925 | 5.277 | — | 5.201 | — | 5.247 | +5.30% | 4/4 |

The [unmodified Speedometer 3.1 release](https://github.com/WebKit/Speedometer/tree/1386415be8fef2f6b6bbdbe1828872471c5d802a) ran in visible 850 × 650 windows at scale 1 with Mesa software graphics. The table gives medians of four fresh browser sessions per executable on each host. The changes use geometric means of ratios within each round. Comparing scores across different rows mixes in differences between machines.

The checks cover all 37,120 actions across 64 sessions, with ten iterations of 20 suites per session. The first two tag comparisons used identical executables in different schedules. The last VM replaced the four-bit trial with the published PR executable. Every executable ran once at each starting position per VM. Each ordered pair of adjacent builds occurred once on each VM.

## Small object property lookups

J8 normally scans the keys of an object with up to eight properties. Each trial stores a short tag for every name in the existing shape header. A single comparison locates candidates across the eight slots. A full string check still resolves collisions. The [isolated tests](speedometer-23-tags.md) give the lookup and construction times and explain the idea from [Abseil’s Swiss tables](https://abseil.io/about/design/swisstables).

| Trial | First vs PR | Wins | Second vs PR | Wins | Last vs PR | Wins | Combined vs PR | Wins | Combined vs 14 | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Four bits | +0.98% | 4/4 | +0.79% | 3/4 | — | — | +0.88% | 7/8 | +6.43% | 8/8 |
| Six bits | +0.94% | 4/4 | +1.42% | 4/4 | +0.57% | 2/4 | +0.98% | 10/12 | +6.46% | 12/12 |

## Application checks

The following changes compare matched times with the reference on the same VM. Negative values mean less time. The PR comparison with Preview 14 uses all four VMs. The four-bit and six-bit trials use two and three VMs respectively. Each paired navigation counts once. The two larger studies therefore contribute more samples. Each trial used a fresh process per navigation, with each randomized order followed by its reverse.

| Workload | PR vs 14 | Wins | PR vs stock 23 | Wins | Four vs PR | Wins | Six vs PR | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | -39.66% | 114/140 | -29.00% | 15/20 | +1.40% | 33/60 | +3.65% | 54/120 |
| Cold pricing call | -6.71% | 114/140 | -1.13% | 9/20 | -2.31% | 53/60 | +0.08% | 71/120 |
| Warmed calls | -19.32% | 139/140 | -11.35% | 19/20 | +1.59% | 25/60 | +0.46% | 54/120 |
| Report load | -28.21% | 79/84 | -2.40% | 9/12 | -0.71% | 19/36 | +0.47% | 36/72 |
| Aggregation | -22.66% | 84/84 | +0.07% | 4/12 | +0.03% | 16/36 | -0.93% | 37/72 |

All 1,536 navigations returned the expected values. The [second tag comparison](speedometer-23-rotate.md) includes 192 additional navigations through the app, layout, article and custom element pages. Those measurements have only eight paired samples per executable on one host.

## Comparison with the published PR build

The [last Windows VM](speedometer-23-direct.md) ran the six-bit build against the [published PR head](https://github.com/sanderlingbrowser/sanderling/tree/e1de3a4ff8606faebd056083de5b9434bb12655f) on Preview 22 in the same rounds. The paired score change was **+0.09%** (2/4 wins, approximate 95% interval -1.46% to +1.66%). That comparison includes upstream changes between Preview 22 and Preview 23. Only the six-bit comparison against the PR on Preview 23 isolates the shape change.

| Windows task | vs Preview 11 | vs Preview 14 | vs earlier PR (e5b858e) | vs PR on 22 | 95% vs PR on 22 | vs PR on 23 | 95% vs PR on 23 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pricing load | -36.73% | -36.69% | -1.22% | +5.20% | -8.04% to +20.35% | +3.65% | -2.87% to +10.59% |
| Cold pricing call | -5.71% | -6.22% | -2.03% | +1.71% | -2.35% to +5.93% | +0.08% | -2.31% to +2.53% |
| Warmed calls | -18.50% | -18.82% | -0.88% | +1.04% | -0.42% to +2.52% | +0.46% | -1.00% to +1.94% |
| Report load | -27.68% | -26.44% | -14.81% | -6.39% | -12.53% to +0.18% | +0.47% | -5.30% to +6.60% |
| Aggregation | -24.01% | -22.84% | -4.29% | +0.39% | -2.23% to +3.07% | -0.93% | -2.78% to +0.95% |

These changes measure elapsed time for the six-bit build. Negative values mean less time. The PR on 22 comparison covers 60 pricing and 36 report pairs. The other columns use 120 and 72 pairs respectively across the three Windows VMs that ran this build. Intervals use paired log times grouped by each order and its reverse. They describe variation within these runs. Other hardware may give different results.

## Linux x64

On [one Linux VM](speedometer-23-linux-tags.md), the six-bit build beat the PR on 23 in all six orders by a paired **+0.74%** (95% interval +0.39% to +1.08%). Its median was **8.144** against Preview 14’s 8.156. The paired change against Preview 14 was **−0.38%** (−1.33% to +0.57%). All 288 separate navigation results matched. The trial took 0.18% longer for warmed calls and 2.41% less time for aggregation than the PR on 23. Both intervals include zero.

The [separate release comparison](speedometer-23-linux.md) saw the PR on 23 gain 0.92% over stock Preview 23 and trail Preview 14 by 0.65%. The Linux trials each ran 18 sessions in a visible 1280 × 900 viewport. Keep the Linux and Windows scores separate.

## Costs and checks

The six-bit filter keeps the shape header at 40 bytes. In the [standalone measurements](speedometer-23-tags.md), mixed lookups on eight-property objects took 28.58% less time and absent keys took 52.13% less time than a linear scan. Single-key lookups cost 11.34% more, deliberate collisions 12.81% more and eight-key shape creation 4.04% more.

The [eight Windows integration tests](https://github.com/sanderlingbrowser/sanderling/actions/runs/52839354632) passed against the measured six-bit executable. They include the collision fixture, changed call targets, exceptions, host strings, DOM upgrades and layout.

The [baseline tests](https://github.com/sanderlingbrowser/sanderling/actions/runs/52806430213/job/163456757521) and [both trial jobs](https://github.com/sanderlingbrowser/sanderling/actions/runs/52808902154) each passed 42 enabled J8 tests with two ignored. Both trial jobs included the new shape search checks. The browser fixtures exercise collisions, property order, prototype getters, deletion, freezing and replacement. Each VM compared all three source builds for exact RGB equality across three mixed-image frames, including the expected boxes and center colors for 508 image placements.

The [session CSV](speedometer-23.csv) includes executable hashes, rotation positions, all iteration scores and GitHub run identifiers. Run `python tools/review_speedometer.py` to verify the Windows rotations and score arithmetic.

The [page timings](speedometer-23-pages.csv) preserve the run order for pricing and reports. Run `python tools/review_pages.py` to recalculate those comparisons and `python tools/review_linux.py` to check the Linux sessions. The [raw lookup counts](speedometer-23-lookup.csv) use A for the unmodified scan, B for four bits and C for six bits.
