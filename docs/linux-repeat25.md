# Pricing and reports on a second Linux host

The [replication](https://github.com/sanderlingbrowser/sanderling/actions/runs/52912062640) used the four unmodified binaries from the [main comparison](linux-tier25.md) on a new VM with an Intel Xeon 6975P-C. The SHA-256 values matched. Each group of 24 rounds included every possible order exactly once. Consecutive pairs reversed the order. The five pricing rotations and three report rotations used fresh browser processes. No Speedometer scores come from these navigations.

Times are medians in milliseconds. The paired changes are geometric means of time ratios. Intervals use log ratios averaged within each order and its reverse. Negative values indicate faster completion. [Navigation data](linux-repeat25-pages.csv)

| Task | Preview 25 | PR 9 on 25 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 175.590 | 169.546 | 170.293 | 169.392 |
| Cold pricing call | 5.980 | 5.740 | 5.920 | 5.820 |
| Warmed calls | 38.010 | 33.110 | 33.225 | 33.175 |
| Report load | 89.110 | 87.007 | 89.291 | 88.178 |
| Aggregation | 24.440 | 23.950 | 24.475 | 23.980 |

All 768 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 25 vs Preview 25 | Pricing load | -4.21% | -6.46% to -1.90% | 87/120 |
| PR 9 on 25 vs Preview 25 | Cold pricing call | -2.08% | -5.56% to +1.52% | 65/120 |
| PR 9 on 25 vs Preview 25 | Warmed calls | -13.24% | -15.26% to -11.16% | 105/120 |
| PR 9 on 25 vs Preview 25 | Report load | -1.39% | -3.26% to +0.51% | 41/72 |
| PR 9 on 25 vs Preview 25 | Aggregation | -0.86% | -3.23% to +1.58% | 44/72 |
| Depth vs Preview 25 | Pricing load | -4.28% | -6.42% to -2.08% | 82/120 |
| Depth vs Preview 25 | Cold pricing call | -1.17% | -4.76% to +2.56% | 66/120 |
| Depth vs Preview 25 | Warmed calls | -11.43% | -13.08% to -9.76% | 103/120 |
| Depth vs Preview 25 | Report load | -0.25% | -2.39% to +1.92% | 34/72 |
| Depth vs Preview 25 | Aggregation | +2.59% | -0.13% to +5.38% | 31/72 |
| Depth and size vs Preview 25 | Pricing load | -4.02% | -6.15% to -1.86% | 89/120 |
| Depth and size vs Preview 25 | Cold pricing call | -1.25% | -4.84% to +2.48% | 70/120 |
| Depth and size vs Preview 25 | Warmed calls | -12.25% | -14.21% to -10.25% | 101/120 |
| Depth and size vs Preview 25 | Report load | -0.88% | -3.01% to +1.31% | 40/72 |
| Depth and size vs Preview 25 | Aggregation | -0.21% | -2.25% to +1.88% | 44/72 |
| Depth vs PR 9 on 25 | Pricing load | -0.07% | -1.10% to +0.97% | 56/120 |
| Depth vs PR 9 on 25 | Cold pricing call | +0.93% | -2.84% to +4.86% | 59/120 |
| Depth vs PR 9 on 25 | Warmed calls | +2.08% | -0.15% to +4.35% | 51/120 |
| Depth vs PR 9 on 25 | Report load | +1.16% | -1.14% to +3.50% | 34/72 |
| Depth vs PR 9 on 25 | Aggregation | +3.47% | +0.33% to +6.71% | 23/72 |
| Depth and size vs PR 9 on 25 | Pricing load | +0.19% | -0.93% to +1.33% | 59/120 |
| Depth and size vs PR 9 on 25 | Cold pricing call | +0.85% | -2.86% to +4.70% | 52/120 |
| Depth and size vs PR 9 on 25 | Warmed calls | +1.13% | -1.42% to +3.75% | 62/120 |
| Depth and size vs PR 9 on 25 | Report load | +0.53% | -1.11% to +2.18% | 34/72 |
| Depth and size vs PR 9 on 25 | Aggregation | +0.66% | -1.69% to +3.06% | 35/72 |
| Depth and size vs Depth | Pricing load | +0.26% | -0.62% to +1.15% | 54/120 |
| Depth and size vs Depth | Cold pricing call | -0.08% | -4.50% to +4.55% | 58/120 |
| Depth and size vs Depth | Warmed calls | -0.93% | -2.90% to +1.09% | 62/120 |
| Depth and size vs Depth | Report load | -0.62% | -2.79% to +1.59% | 36/72 |
| Depth and size vs Depth | Aggregation | -2.72% | -5.22% to -0.16% | 44/72 |
