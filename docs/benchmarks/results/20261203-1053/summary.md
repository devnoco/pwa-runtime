# Results

Medians. Memory is the sum over all processes of each product with all sites open.

| Product | State | Private working set (MiB) | Private bytes (MiB) | Processes |
|---|---|---:|---:|---:|
| chrome | active | 359.3 | 467.7 | 12 |
| chrome | minimized-10s | 356.6 | 467.9 | 12 |
| chrome | minimized-60s | 343.1 | 453.3 | 12 |
| edge | active | 819.2 | 974.7 | 14 |
| edge | minimized-10s | 867.7 | 1036.8 | 15 |
| edge | minimized-60s | 792.3 | 948.7 | 14 |
| pwa-runtime | active | 403.9 | 517.4 | 11 |
| pwa-runtime | minimized-10s | 237.6 | 495.9 | 11 |
| pwa-runtime | minimized-60s | 4 | 5.1 | 1 |

Processes still running 20 s after closing every window (all runs): chrome: 0, edge: 0, pwa-runtime: 0
