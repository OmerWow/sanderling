# Investigating delays on the macOS VM

These three diagnostics test different explanations for the delays in the stock Preview 22 results. They contribute no scores to the release or PR comparisons.

## The long chart action

The [timing run](https://github.com/sanderlingbrowser/sanderling/actions/runs/52778158649) used the same executable as the packaged Preview 22 measurement. I matched 1,160 page timing intervals to all ten iterations. The largest difference between a reported measurement and its timing interval was 4.17 ms. The browser emitted no internal step logs.

For the synchronous part of Perf-Dashboard’s SelectingRange action, the table counts CPU time only between successive process observations wholly inside each interval. CPU time can exceed elapsed time with multiple cores. A dash indicates that no complete sample interval fit.

| Iteration | Action ms | Sampled seconds | Browser CPU s | Child CPU s | Intervals |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2452 | 2.29 | 2.30 | 0.03 | 5 |
| 2 | 537 | — | — | — | 0 |
| 3 | 6568 | 5.80 | 0.27 | 0.06 | 13 |
| 4 | 3517 | 2.72 | 0.24 | 0.05 | 6 |
| 5 | 4282 | 3.48 | 0.20 | 0.06 | 8 |
| 6 | 1395 | 0.57 | 0.05 | 0.04 | 1 |
| 7 | 8851 | 8.63 | 0.22 | 0.08 | 19 |
| 8 | 1658 | 1.39 | 0.13 | 0.03 | 3 |
| 9 | 3387 | 2.90 | 0.04 | 0.05 | 6 |
| 10 | 11912 | 11.07 | 0.07 | 0.08 | 23 |

In iteration 10, the browser and its children used about 0.15 CPU seconds over 11.07 sampled seconds. This points to time spent waiting. The sample does not identify what woke the browser.

## The first frames

Two other Mac runs timed out in the first iteration. The [first](https://github.com/sanderlingbrowser/sanderling/actions/runs/52779854905) yielded no stacks. The [second](https://github.com/sanderlingbrowser/sanderling/actions/runs/52780492210) captured four short windows selected when the browser was busy and the content process was mostly idle. Apple’s sample tool recorded both processes. These counts include all matching call branches on the selected threads.

| Window | Main thread in WebView::paint | Script thread waiting for SVG image keys |
| ---: | ---: | ---: |
| 1 | 169/169 | 175/175 |
| 2 | 181/181 | 171/171 |
| 3 | 172/174 | 177/177 |
| 4 | 157/162 | 174/176 |
| Total | 679/686 | 697/699 |

The main thread was drawing through OpenGL while the content thread waited for a reply from Paint inside InlineSvgs::new_key. This suggests moving the request earlier or using already reserved keys. These samples cover a different run and cannot establish why the chart action took seconds.

## Queued window events

The [standalone winit test](https://github.com/sanderlingbrowser/sanderling/actions/runs/52781119697) alternated which policy ran first across eight rounds. The trial set ControlFlow::Poll when the user event arrived, then restored Wait as soon as the pump returned. The table shows median elapsed milliseconds from the start of each case, including the planned delay for the waiting case. Idle checks had no event.

| Event arrival | Default handled | Trial handled | Default returned | Trial returned |
| --- | ---: | ---: | ---: | ---: |
| queued | 0.251 | 0.491 | 4.949 | 0.764 |
| waiting | 55.899 | 73.100 | 55.983 | 73.212 |
| idle | — | — | 12.894 | 11.597 |

The trial only affects the visible automation window on the Mac. The ordinary browser window has its own event loop. This probe does not measure page loads or establish a change in Speedometer.
