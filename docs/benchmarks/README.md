# Benchmarks

[한국어](README.ko.md)

How much memory the same five web apps use in PWA Runtime, Microsoft Edge and Google Chrome, how long they take to open, and how long a sleeping PWA Runtime app takes to come back. The script that measured it is in this folder, so you can run it on your own PC.

## Results (2026-12-03)

One Windows laptop, one network, medians. Raw numbers are in [`results/`](results/).

| | |
|---|---|
| PC | Intel Core i5-12500H, 16 GB, Windows 11 Pro 26200 |
| PWA Runtime | 0.2.2 (WebView2 158.0.4370.45) |
| Microsoft Edge | 158.0.4370.45 |
| Google Chrome | 158.0.8127.107 |
| Sites | [Excalidraw](https://excalidraw.com/), [DevDocs](https://devdocs.io/), [Squoosh](https://squoosh.app/) (PWAs), [Wikipedia](https://en.wikipedia.org/wiki/Main_Page), [Hacker News](https://news.ycombinator.com/) (plain websites) |

### Memory with all five apps open

Sum over every process of each product. "Memory" is the private working set, the Memory column of Task Manager. "Committed" is private bytes: memory the processes hold, including what Windows has moved out of RAM.

| State | PWA Runtime | Edge | Chrome |
|---|---:|---:|---:|
| All open | 404 MiB (committed 517) | 819 MiB (975) | 359 MiB (468) |
| Minimized for 10 s | 238 MiB (496) | 868 MiB (1,037) | 357 MiB (468) |
| Minimized for 60 s | **4 MiB (5)** | 792 MiB (949) | 343 MiB (453) |
| Processes (all open → 60 s) | 11 → 1 | 14 → 14 | 12 → 12 |

3 runs; each run's numbers were within 3% of each other.

### Opening an app: launch to the page's load event (ms)

| Site | PWA Runtime | Edge | Chrome |
|---|---:|---:|---:|
| Excalidraw | 1,290 | 1,483 | 1,360 |
| DevDocs | 436 | 488 | 418 |
| Squoosh | 460 | 444 | 401 |
| Wikipedia | 848 | 949 | 870 |
| Hacker News | 1,040 | 1,102 | 1,127 |

5 runs per site and product.

### Waking a sleeping PWA Runtime app: restoring the window to the page's load event (ms)

| Excalidraw | DevDocs | Squoosh | Wikipedia | Hacker News |
|---:|---:|---:|---:|---:|
| 1,291 | 351 | 365 | 731 | 896 |

5 runs per site. Edge and Chrome have nothing to compare here: they never unload a minimized app window, so restoring it is immediate.

## How to read this

- **While apps are open, PWA Runtime uses about as much as Chrome.** All three run the same Chromium engine; PWA Runtime is not lighter while you use an app.
- **The difference is what happens when you stop using an app.** Edge and Chrome keep a minimized app window loaded; their memory-saving features only unload background tabs in tabbed windows. PWA Runtime unloads an app 30 seconds after it is minimized (the default; `--hibernate-after` changes it) and stops the WebView2 engine when every app sleeps, leaving only its own 4 MiB process.
- **The price is waiting when you come back:** a sleeping app loads again, about as long as opening it the first time. Apps that play sound, use the camera, microphone or screen sharing, or download a file don't sleep.
- **The drop after 10 seconds is not real yet.** Windows moves part of a minimized window's memory out of RAM, so the Memory column falls (404 → 238 MiB) while committed memory barely moves (517 → 496 MiB). That memory comes back as soon as the window is used. The real drop is the one after sleeping.
- **Opening an app takes about the same time everywhere,** within about 0.2 seconds on these sites.
- **Edge in an empty profile uses more than twice what Chrome does** here, even with nothing signed in. We didn't look into why.
- **If you already keep a browser open,** apps installed from it share the browser's own processes, so each extra app costs less than these totals. These numbers are for running only these apps.

## Method

`bench.ps1` does everything, `lib.ps1` holds the helpers.

- **Profiles.** Each product starts from an empty profile in `%LOCALAPPDATA%\pwa-runtime-bench`: PWA Runtime with `LOCALAPPDATA` and `APPDATA` pointed there, and the browsers with `--user-data-dir`. No sign-ins, extensions or other tabs. Before measuring, every product opens all sites once and closes, so first-run work and empty caches don't count.
- **Apps.** PWA Runtime installs each site with `pwa-runtime install` and opens it with `pwa-launch`, like the Start menu does. The browsers open each site with `--app=<url>`, the same window an installed PWA gets, at 1200×800.
- **Memory.** All five apps are opened 3 seconds apart and left alone for 60 seconds. Then the private working set and private bytes of the product's process tree are summed (the PWA Runtime hub or the browser process and all their children), every window gets the same minimize message as the title bar button, and the sums are taken again after 10 and 60 seconds. Last, every window is closed and the script checks that no process is left after 20 seconds (none was). Products take turns within each run.
- **Opening.** For each site, the product starts from nothing (no process running), and the time runs from starting it to the page's `loadEventEnd`, read through the DevTools protocol (`--remote-debugging-port`). Products take turns site by site.
- **Waking.** All five apps are opened, minimized and put to sleep with `pwa-runtime sleep`. Once the hub reports every app asleep, one window is restored and timed to its page's `loadEventEnd`; then the next.

## Limits

- One PC, one network connection, one day. Sites change and networks vary; compare products within a run, not with numbers from another day.
- Timing runs have remote debugging on, which all three products get alike. Memory runs don't.
- The browsers run as `--app` windows of a fresh profile, not PWAs installed into your everyday profile (see "If you already keep a browser open" above).
- The memory results and the timing results come from two runs on the same day: [`results/20261203-1053`](results/20261203-1053) (memory) and [`results/20261203-1222`](results/20261203-1222) (opening and waking). The first run also timed opening and waking, but the script then read a page as loaded while it was still the initial `about:blank`, which made PWA Runtime look faster on sites without a service worker. Those rows were removed and measured again after fixing the script.

## Run it yourself

Close every PWA Runtime app and the manager first (the benchmark runs its own hub), close what you can, and leave the PC alone: windows open, minimize and close on their own. The full run takes about 40 minutes.

```powershell
./docs/benchmarks/bench.ps1                          # memory, opening and waking
./docs/benchmarks/bench.ps1 -Phases memory           # only memory
./docs/benchmarks/bench.ps1 -Runs 1 -ColdRuns 1 -SettleSeconds 20 -MinimizedSeconds 40   # quick check
```

It uses the installed PWA Runtime (`-RuntimeDir` picks another copy) and Edge and Chrome from their default folders, and writes `results/<date-time>/` with the raw rows (`results.csv`), the medians (`summary.md`) and the versions it ran (`environment.json`). `-Sites` measures other sites.
