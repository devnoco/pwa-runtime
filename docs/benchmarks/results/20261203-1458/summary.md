# Results

Medians. Memory is the sum over all processes of each product with all sites open.

| Product | State | Private working set (MiB) | Private bytes (MiB) | Processes |
|---|---|---:|---:|---:|
| chrome | active | 1045.2 | 1340 | 17 |
| chrome | minimized-10s | 1041.5 | 1335.4 | 17 |
| chrome | minimized-60s | 1005.8 | 1307.6 | 16 |
| edge | active | 1623 | 1975.4 | 19 |
| edge | minimized-10s | 1671.7 | 2040.1 | 20 |
| edge | minimized-60s | 1561.6 | 1904.4 | 18 |
| pwa-runtime | active | 973.9 | 1274.6 | 15 |
| pwa-runtime | minimized-10s | 473.4 | 1247.1 | 15 |
| pwa-runtime | minimized-60s | 4.4 | 5.6 | 1 |

Processes still running 20 s after closing every window (all runs): chrome: 0, edge: 0, pwa-runtime: 0

## Cold start: launch to load event (ms)

| Site | pwa-runtime | edge | chrome |
|---|---:|---:|---:|
| excalidraw.com | 1437 | 1481 | 1406 |
| devdocs.io | 444 | 517 | 449 |
| squoosh.app | 455 | 478 | 442 |
| en.wikipedia.org | 924 | 1026 | 882 |
| news.ycombinator.com | 856 | 949 | 1057 |
| www.youtube.com | 1278 | 1273 | 945 |
| www.google.com | 733 | 849 | 731 |

## Resume from sleep: restore to load event (ms)

| Site | pwa-runtime |
|---|---:|
| excalidraw.com | 1254 |
| devdocs.io | 364 |
| squoosh.app | 370 |
| en.wikipedia.org | 722 |
| news.ycombinator.com | 834 |
| www.youtube.com | 1179 |
| www.google.com | 664 |
