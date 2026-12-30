# Property lookup in small J8 objects

The [standalone Windows job](https://github.com/sanderlingbrowser/sanderling/actions/runs/52807738584) ran the same Rust measurements on AMD EPYC 7763 64-Core Processor. All three binaries had a 40-byte shape header. Each program ran once to warm up, then twelve times in two cycles of all six orders. The measurements exclude compilation and browser startup. They do not enter Speedometer scores.

The [reference](https://github.com/sanderlingbrowser/sanderling/commit/f4be6d136c8759e46077047a65c9ca80095279c8) checks each property name in turn on small shapes. The [four-bit version](https://github.com/sanderlingbrowser/sanderling/commit/99ae0a1a708a0544319ceecc15847a7179400605) uses the counter reserved for larger shapes. The [six-bit version](https://github.com/sanderlingbrowser/sanderling/commit/678376be9c309fb2e613e2182031933c812bcca8) also uses spare bits in the flags word. Each compares all eight tags at once and verifies every candidate against the full name. These filters borrow the idea of slot tags from [Abseil’s Swiss tables](https://abseil.io/about/design/swisstables).

The table shows median nanoseconds per lookup or per creation of an eight-slot shape. Time changes are geometric means of the twelve matched ratios with the reference. Lower is better. The colliding case queries names with identical lengths and first and last bytes, forcing both variants to verify candidate names.

| Case | Reference | Four bits | Six bits | Four vs ref | Six vs ref | Four wins | Six wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| empty | 5.26 | 4.64 | 4.64 | -11.47% | -11.77% | 12/12 | 12/12 |
| one | 6.36 | 6.40 | 7.14 | -0.14% | +11.34% | 5/12 | 0/12 |
| two | 7.99 | 6.77 | 7.58 | -14.79% | -4.48% | 12/12 | 11/12 |
| four | 11.57 | 7.47 | 8.19 | -35.44% | -29.04% | 12/12 | 12/12 |
| six | 12.83 | 9.50 | 9.92 | -26.20% | -23.57% | 12/12 | 12/12 |
| eight | 12.89 | 8.48 | 9.16 | -33.91% | -28.58% | 12/12 | 12/12 |
| present | 13.56 | 10.75 | 10.96 | -20.80% | -19.44% | 12/12 | 12/12 |
| missing | 14.12 | 6.00 | 6.78 | -57.64% | -52.13% | 12/12 | 12/12 |
| colliding | 25.65 | 31.15 | 28.83 | +20.83% | +12.81% | 0/12 | 0/12 |
| nine | 12.00 | 12.15 | 12.25 | +0.91% | +1.60% | 4/12 | 1/12 |
| indexed | 14.48 | 14.56 | 14.78 | +0.47% | +2.80% | 3/12 | 2/12 |
| build | 143.17 | 151.07 | 149.02 | +7.21% | +4.04% | 3/12 | 3/12 |

The [first timing attempt](https://github.com/sanderlingbrowser/sanderling/actions/runs/52806986068) stopped when the standalone driver rotated a short slice by an offset based on a longer array. The correction bounds the rotation by the length of the slice itself. No timings from that attempt are included.

[Raw lookup measurements](speedometer-23-lookup.csv)
