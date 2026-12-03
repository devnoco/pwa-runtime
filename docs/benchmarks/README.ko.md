# 벤치마크

[English](README.md)

같은 웹 앱 일곱 개를 PWA Runtime, Microsoft Edge, Google Chrome에서 열었을 때 메모리를 얼마나 쓰는지, 여는 데 얼마나 걸리는지, 그리고 잠든 PWA Runtime 앱이 다시 열리는 데 얼마나 걸리는지 쟀다. 측정 스크립트가 이 폴더에 있으니 자기 PC에서 직접 돌려 볼 수 있다.

## 결과 (2026-12-03)

Windows 노트북 한 대, 네트워크 하나에서 스크립트를 한 번 돌려 얻은 중앙값이다. 측정값 원본은 [`results/20261203-1458`](results/20261203-1458)에 있다.

| | |
|---|---|
| PC | Intel Core i5-12500H, 16 GB, Windows 11 Pro 26200 |
| PWA Runtime | 0.2.3 (WebView2 158.0.4370.45) |
| Microsoft Edge | 158.0.4370.45 |
| Google Chrome | 158.0.8127.107 |
| 사이트 | [Excalidraw](https://excalidraw.com/), [DevDocs](https://devdocs.io/), [Squoosh](https://squoosh.app/), [YouTube](https://www.youtube.com/), [Google 지도](https://www.google.com/maps) (PWA), [Wikipedia](https://en.wikipedia.org/wiki/Main_Page), [Hacker News](https://news.ycombinator.com/) (일반 웹사이트) |

### 앱 일곱 개를 모두 열었을 때 메모리

제품마다 모든 프로세스를 합한 값이다. "메모리"는 개인 작업 집합으로, 작업 관리자의 메모리 열과 같다. 괄호 안 "커밋"은 개인 바이트로, Windows가 RAM 밖으로 내보낸 것까지 포함해 프로세스가 잡고 있는 메모리다.

| 상태 | PWA Runtime | Chrome | Edge |
|---|---:|---:|---:|
| 모두 열림 | **974 MiB** (커밋 1,275) | 1,045 MiB (1,340) | 1,623 MiB (1,975) |
| 최소화 10초 뒤 | 473 MiB (1,247) | 1,042 MiB (1,335) | 1,672 MiB (2,040) |
| 최소화 60초 뒤 | **4 MiB (6)** | 1,006 MiB (1,308) | 1,562 MiB (1,904) |
| 프로세스 수 (모두 열림 → 60초 뒤) | 15 → 1 | 17 → 16 | 19 → 18 |

3회 측정했고, 모든 회차가 중앙값에서 7% 안이었다.

### 앱 열기: 실행부터 페이지 load 이벤트까지 (ms)

| 사이트 | PWA Runtime | Chrome | Edge |
|---|---:|---:|---:|
| Excalidraw | 1,437 | 1,406 | 1,481 |
| DevDocs | 444 | 449 | 517 |
| Squoosh | 455 | 442 | 478 |
| YouTube | 1,278 | 945 | 1,273 |
| Google 지도 | 733 | 731 | 849 |
| Wikipedia | 924 | 882 | 1,026 |
| Hacker News | 856 | 1,057 | 949 |

사이트와 제품마다 5회씩 쟀다.

### 잠든 PWA Runtime 앱 깨우기: 창을 복원한 순간부터 페이지 load 이벤트까지 (ms)

| Excalidraw | DevDocs | Squoosh | YouTube | Google 지도 | Wikipedia | Hacker News |
|---:|---:|---:|---:|---:|---:|---:|
| 1,254 | 364 | 370 | 1,179 | 664 | 722 | 834 |

사이트마다 5회씩 쟀다. Edge와 Chrome은 최소화한 앱 창을 내리지 않아서 복원이 바로 되므로 비교할 값이 없다.

## 결과 읽는 법

- **앱을 쓰는 동안에는 PWA Runtime이 Chrome보다 조금 적게 쓴다**(여기서는 7%). Edge보다는 40%쯤 적다. 셋 다 같은 Chromium 엔진이고, 차이는 대부분 창을 그리는 방식에서 난다.
- **큰 차이는 앱을 안 쓸 때 생긴다.** Edge와 Chrome은 최소화한 앱 창을 그대로 띄워 둬서 1 GB 넘게 계속 잡고 있다. 메모리 절약 기능은 탭이 여러 개인 일반 창의 뒤쪽 탭만 내린다. PWA Runtime은 최소화하고 30초가 지나면 앱을 내리고(기본값, `--hibernate-after`로 바꿀 수 있다), 모든 앱이 잠들면 WebView2 엔진도 끝내서 4 MiB짜리 자기 프로세스 하나만 남는다.
- **대가는 다시 열 때의 기다림이다.** 잠든 앱은 페이지를 다시 불러오고, 처음 열 때와 비슷하게 걸린다. 소리를 내거나 카메라, 마이크, 화면 공유를 쓰거나 파일을 내려받는 중인 앱은 잠들지 않는다.
- **최소화 10초 뒤의 감소는 아직 진짜가 아니다.** Windows가 최소화된 창의 메모리 일부를 RAM 밖으로 내보내서 메모리 열은 줄어들지만(974 → 473 MiB), 커밋은 거의 그대로다(1,275 → 1,247 MiB). 창을 다시 쓰면 바로 돌아오는 메모리다. 진짜 감소는 잠든 뒤의 값이다.
- **앱을 여는 시간은 셋이 거의 같다.** YouTube는 Chrome이 0.3초쯤 빨랐고, 나머지 사이트는 0.2초 안쪽으로 차이가 났다.
- **빈 프로필 Edge는 로그인한 것이 없는데도 Chrome보다 많이 쓴다.** 이유는 따로 살펴보지 않았다.
- **평소 브라우저를 켜 두고 쓴다면** 그 브라우저로 설치한 앱은 브라우저 본체 프로세스를 함께 쓰므로 앱 하나가 더하는 메모리는 위 합계보다 적다. 반면 PWA Runtime은 자기 엔진을 따로 띄운다. 위 값은 이 앱들만 띄웠을 때다.

## 측정 방법

`bench.ps1`이 모든 과정을 하고, `lib.ps1`에 보조 함수가 있다.

- **프로필.** 제품마다 `%LOCALAPPDATA%\pwa-runtime-bench`에 빈 프로필을 만든다. PWA Runtime은 `LOCALAPPDATA`와 `APPDATA`를 그 폴더로 돌리고, 브라우저는 `--user-data-dir`를 쓴다. 로그인, 확장, 다른 탭은 없다. 재기 전에 제품마다 모든 사이트를 한 번 열었다 닫아서 첫 실행 작업과 빈 캐시는 측정에 넣지 않는다.
- **앱.** PWA Runtime은 `pwa-runtime install`로 사이트를 설치하고 시작 메뉴처럼 `pwa-launch`로 연다. 브라우저는 설치한 PWA와 같은 창인 `--app=<url>`로 1200×800 크기로 연다.
- **메모리.** 앱을 3초 간격으로 모두 열고 60초 동안 둔다. 그다음 제품의 프로세스 트리(PWA Runtime 허브 또는 브라우저 프로세스와 그 하위 프로세스 전부)의 개인 작업 집합과 개인 바이트를 합하고, 모든 창에 제목 표시줄 최소화 버튼과 같은 메시지를 보낸 뒤 10초, 60초 뒤에 다시 합한다. 마지막으로 모든 창을 닫고 20초 뒤 남은 프로세스가 없는지 확인한다(하나도 없었다). 회차마다 제품을 번갈아 잰다.
- **열기.** 사이트마다 아무 프로세스도 없는 상태에서 제품을 실행하고, 실행 시각부터 문서가 그 사이트 출처로 바뀐 뒤 DevTools 프로토콜(`--remote-debugging-port`)로 읽은 페이지의 `loadEventEnd`까지를 잰다. 사이트마다 제품을 번갈아 잰다.
- **깨우기.** 앱을 모두 열고 최소화한 다음 `pwa-runtime sleep`으로 재운다. 허브가 모든 앱이 잠들었다고 알리면 창 하나를 복원하고 그 페이지의 `loadEventEnd`까지를 잰다. 다음 창도 같은 방법으로 잰다.

## 한계

- PC 한 대, 네트워크 하나, 한 번 돌린 값이다. 사이트도 네트워크도 바뀌므로 같은 측정 안에서 제품끼리 비교하고, 다른 날 잰 값과는 비교하지 않는다.
- 시간을 잴 때는 세 제품 모두 원격 디버깅을 켰다. 메모리를 잴 때는 켜지 않았다.
- 브라우저는 평소 쓰는 프로필에 설치한 PWA가 아니라 새 프로필의 `--app` 창으로 쟀다(위 "평소 브라우저를 켜 두고 쓴다면" 참고).
- Notion, ChatGPT처럼 로그인해야 하는 앱은 빈 프로필로 잴 수 없다. 무거운 앱의 대표로 YouTube와 Google 지도를 넣었다.

## 직접 돌려 보기

먼저 PWA Runtime 앱과 관리 창을 모두 닫고(벤치마크가 자기 허브를 띄운다. 최소화된 채 잠든 앱도 열린 앱이다), 닫을 수 있는 프로그램은 닫은 다음 PC를 쓰지 않는다. 창이 저절로 열리고 최소화되고 닫힌다. 전체 측정은 45분쯤 걸린다.

```powershell
./docs/benchmarks/bench.ps1                          # 메모리, 열기, 깨우기
./docs/benchmarks/bench.ps1 -Phases memory           # 메모리만
./docs/benchmarks/bench.ps1 -Runs 1 -ColdRuns 1 -SettleSeconds 20 -MinimizedSeconds 40   # 빠른 확인
```

설치된 PWA Runtime(`-RuntimeDir`로 다른 사본 지정)과 기본 폴더의 Edge, Chrome을 쓰고, `results/<날짜-시각>/`에 측정값 원본(`results.csv`), 중앙값(`summary.md`), 실행한 버전(`environment.json`)을 남긴다. `-Sites`로 다른 사이트를 잴 수 있다.
