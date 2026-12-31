# Pricing and reports on a second Linux host

The [replication](https://github.com/sanderlingbrowser/sanderling/actions/runs/52875567584) used the four unmodified binaries from the [main comparison](linux-tier24.md) on a new VM with an Intel Xeon 6975P-C. The SHA-256 values matched. Each group of 24 rounds included every possible order exactly once. Consecutive pairs reversed the order. The five pricing rotations and three report rotations used fresh browser processes. No Speedometer scores come from these navigations.

Times are medians in milliseconds. The paired changes are geometric means of time ratios. Intervals use log ratios averaged within each order and its reverse. Negative values indicate faster completion. [Navigation data](linux-repeat24-pages.csv)

| Task | Preview 24 | PR 9 on 24 | Depth | Depth and size |
| --- | ---: | ---: | ---: | ---: |
| Pricing load | 178.526 | 173.816 | 173.415 | 173.288 |
| Cold pricing call | 6.060 | 6.050 | 5.900 | 5.930 |
| Warmed calls | 37.935 | 33.315 | 33.395 | 33.355 |
| Report load | 89.886 | 89.005 | 89.980 | 90.281 |
| Aggregation | 24.125 | 24.105 | 24.015 | 24.175 |

All 768 page checks matched their expected values.

| Build vs reference | Task | Paired time | Approx. 95% | Faster |
| --- | --- | ---: | ---: | ---: |
| PR 9 on 24 vs Preview 24 | Pricing load | -3.81% | -6.08% to -1.49% | 85/120 |
| PR 9 on 24 vs Preview 24 | Cold pricing call | +0.56% | -3.10% to +4.37% | 56/120 |
| PR 9 on 24 vs Preview 24 | Warmed calls | -10.49% | -12.22% to -8.72% | 102/120 |
| PR 9 on 24 vs Preview 24 | Report load | +0.57% | -1.79% to +3.00% | 33/72 |
| PR 9 on 24 vs Preview 24 | Aggregation | -1.31% | -3.99% to +1.45% | 41/72 |
| Depth vs Preview 24 | Pricing load | -3.75% | -6.09% to -1.36% | 86/120 |
| Depth vs Preview 24 | Cold pricing call | -0.19% | -4.24% to +4.04% | 58/120 |
| Depth vs Preview 24 | Warmed calls | -11.86% | -13.93% to -9.74% | 100/120 |
| Depth vs Preview 24 | Report load | +0.82% | -1.40% to +3.10% | 39/72 |
| Depth vs Preview 24 | Aggregation | -1.12% | -3.66% to +1.49% | 41/72 |
| Depth and size vs Preview 24 | Pricing load | -4.03% | -5.98% to -2.04% | 92/120 |
| Depth and size vs Preview 24 | Cold pricing call | -1.06% | -4.63% to +2.65% | 62/120 |
| Depth and size vs Preview 24 | Warmed calls | -11.94% | -13.97% to -9.87% | 102/120 |
| Depth and size vs Preview 24 | Report load | +0.69% | -1.23% to +2.65% | 36/72 |
| Depth and size vs Preview 24 | Aggregation | -0.66% | -3.15% to +1.88% | 35/72 |
| Depth vs PR 9 on 24 | Pricing load | +0.06% | -1.19% to +1.32% | 64/120 |
| Depth vs PR 9 on 24 | Cold pricing call | -0.75% | -4.48% to +3.13% | 56/120 |
| Depth vs PR 9 on 24 | Warmed calls | -1.54% | -3.54% to +0.51% | 58/120 |
| Depth vs PR 9 on 24 | Report load | +0.25% | -1.47% to +2.00% | 36/72 |
| Depth vs PR 9 on 24 | Aggregation | +0.19% | -2.26% to +2.70% | 37/72 |
| Depth and size vs PR 9 on 24 | Pricing load | -0.23% | -1.49% to +1.05% | 64/120 |
| Depth and size vs PR 9 on 24 | Cold pricing call | -1.61% | -5.72% to +2.67% | 66/120 |
| Depth and size vs PR 9 on 24 | Warmed calls | -1.63% | -3.48% to +0.25% | 60/120 |
| Depth and size vs PR 9 on 24 | Report load | +0.12% | -1.54% to +1.80% | 34/72 |
| Depth and size vs PR 9 on 24 | Aggregation | +0.65% | -1.89% to +3.26% | 34/72 |
| Depth and size vs Depth | Pricing load | -0.29% | -1.54% to +0.98% | 59/120 |
| Depth and size vs Depth | Cold pricing call | -0.87% | -5.02% to +3.46% | 67/120 |
| Depth and size vs Depth | Warmed calls | -0.09% | -2.15% to +2.01% | 64/120 |
| Depth and size vs Depth | Report load | -0.13% | -1.73% to +1.49% | 39/72 |
| Depth and size vs Depth | Aggregation | +0.46% | -2.38% to +3.38% | 31/72 |
