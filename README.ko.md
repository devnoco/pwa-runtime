# PWA Runtime

[English](README.md)

**안 쓸 때는 메모리를 돌려주는, Windows 앱이 된 웹 앱.**

웹사이트나 PWA를 브라우저와 따로 떨어진 앱으로 설치한다. 시작 메뉴에서 열고, 창도 로그인도 앱마다 따로다. 창을 최소화하면 30초 뒤 앱이 잠들고 메모리를 Windows에 돌려준다. 다시 열면 보던 페이지를 다시 불러온다.

![PWA Runtime 관리 창: 앱을 최소화하면 쉬는 중이 되고, PWA Runtime이 쓰는 메모리가 747 MB에서 380 MB로 줄어든다](docs/images/manager-sleep-ko.gif)

| 웹 앱 일곱 개 (YouTube, Google 지도, Excalidraw 등) | PWA Runtime | Chrome | Edge |
|---|---:|---:|---:|
| 쓰는 중 | 974 MiB | 1,045 MiB | 1,623 MiB |
| 최소화하고 1분 뒤 | **4 MiB** | 1,006 MiB | 1,562 MiB |

노트북 한 대에서 같은 사이트를 빈 프로필로 열어 잰 값이다. 측정 방법, 여는 시간, 한계는 [벤치마크](docs/benchmarks/README.ko.md)에 있다.

로컬 AI 모델, Android 빌드나 에뮬레이터, 큰 컴파일처럼 다른 작업에 메모리가 많이 필요할 때 특히 쓸모 있다. 웹 앱을 켜 둔 채 최소화만 해 두면 자리를 비켜 준다.

## 시작하기

1. [최신 릴리스](https://github.com/devnoco/pwa-runtime/releases/latest)에서 `pwa-runtime-<버전>-win-x64.zip`을 받아 압축을 푼다.
2. `pwa-runtime.exe`를 더블클릭하고 질문에 답하거나, 그 폴더에서 PowerShell을 열고 실행한다.
   ```powershell
   .\pwa-runtime.exe setup        # 사용자 단위 설치, 관리자 권한 불필요
   ```
   더블클릭했을 때 파란색 "Windows의 PC 보호" 창이 뜨면 "추가 정보"를 누르고 "실행"을 누른다. 아직 코드 서명을 하지 않아서 Windows가 이 프로그램을 알아보지 못해 뜨는 창이다.
3. 앱을 설치한다. [Chrome 웹 스토어](https://chromewebstore.google.com/detail/pcmfiffemkedkkpblcnkdcbcohlopaik)나 [Microsoft Edge 추가 기능](https://microsoftedge.microsoft.com/addons/detail/oonmdmokehjlfmgcgiaillllhknpmhee)에서 브라우저 버튼을 추가하고 사이트에서 "앱으로 설치"를 누르거나, 새 터미널에서 실행한다.
   ```powershell
   pwa-runtime install --url https://memo.devnoco.com/
   ```

Windows 10/11(x64)과 WebView2 런타임이 필요하다(Windows 11에는 기본으로 들어 있다). 제거는 설정 > 앱 > 설치된 앱 > PWA Runtime에서 하거나 `pwa-runtime setup --uninstall`을 실행한다(`--purge-apps`를 붙이면 앱 데이터까지 지운다).

## 할 수 있는 것

- **독립된 앱**: 앱마다 시작 메뉴에서 자기 창으로 열리고, 로그인과 데이터도 따로 보관한다. 웹 앱 manifest가 없는 사이트도 페이지 제목과 아이콘으로 설치된다.
- **최소화하면 잠들기**: 최소화한 앱은 30초 뒤 잠들고 WebView2 프로세스가 내려간다. 모든 앱이 잠들면 엔진도 끝난다. 소리 재생, 카메라·마이크·화면 공유, 파일 다운로드 중인 앱은 끝날 때까지 깨어 있다.
- **관리 창**: 앱 열기와 한 번에 모두 닫기, 실행 중인 앱별 메모리 확인, 앱마다 메모리를 비우기까지의 시간 정하기, 사이트에서 바뀐 이름과 아이콘 반영, 이름이나 아이콘 바꾸기, 앱별 저장 공간 확인, 캐시 정리, 앱 데이터를 다른 드라이브로 옮기기를 한다.
- **도구 모음 대신 단축키**: Alt+←/→와 마우스 뒤로/앞으로 버튼으로 이동하고, F5로 새로고침하고, Alt+Home으로 앱 첫 페이지에 돌아간다.
- **확인은 사용자가**: 창 제목에 항상 앱의 출처 사이트를 보여 주고, 사용자가 확인하지 않으면 아무것도 설치하지 않는다.
- **작고 열려 있다**: Windows에 이미 있는 WebView2 엔진을 쓰고, 서명된 업데이트로 스스로 업데이트한다. 라이선스는 MIT 또는 Apache-2.0이다.

## 알아 둘 점

- 잠든 앱은 다시 열 때 페이지를 새로 불러온다. 처음 열 때와 비슷하게 걸린다(벤치마크에서 0.4~1.3초).
- Chrome이나 Edge를 하루 종일 켜 두고 쓴다면, 그 브라우저로 설치한 앱은 브라우저 프로세스를 함께 쓰지만 PWA Runtime은 자기 엔진을 따로 띄운다. 이 경우 이득은 잠든 앱에서 나온다.

## 설치 자세히

`setup`이 하는 일: `%LOCALAPPDATA%\pwa-runtime\bin` 배치, 사용자 PATH 추가, 브라우저 확장 호스트 등록(Edge/Chrome), "설치된 앱" 등록, WebView2 런타임 확인. 확장 프로그램은 [`extension/README.md`](extension/README.md) 참고.

소스에서 빌드하려면 Rust(MSVC 툴체인)와 Visual Studio Build Tools(C++ x64 도구 + Windows SDK)가 필요하다.
## 사용법

소스에서 빌드하는 경우([설치 자세히](#설치-자세히) 참고):

```powershell
cargo build --release
.\target\release\pwa-runtime.exe doctor
.\target\release\pwa-runtime.exe inspect --url https://memo.devnoco.com/
.\target\release\pwa-runtime.exe run --url https://memo.devnoco.com/ --hibernate-after 30
```

### 설치형 사용 (시작 메뉴)

```powershell
.\target\release\pwa-runtime.exe install --url https://memo.devnoco.com/   # 확인 후 설치 (--desktop: 바탕화면 바로가기)
pwa-runtime list
pwa-runtime info memo.devnoco.com
pwa-runtime launch memo.devnoco.com          # 콘솔에서 실행(로그 출력)
pwa-runtime update                           # 설치한 앱의 이름, 아이콘이 바뀌었는지 보고 확인 후 반영 (--check: 보기만)
pwa-runtime manager                          # 관리 화면
pwa-runtime rename memo.devnoco.com "내 메모"     # 앱과 바로가기 이름을 바꿈 (--reset: 사이트 이름으로 되돌림)
pwa-runtime icon memo.devnoco.com --file logo.png   # 아이콘을 원하는 이미지로 바꿈 (--reset: 사이트 아이콘으로 되돌림)
pwa-runtime sleep                            # 최소화한 앱의 메모리를 지금 비움 (열면 다시 불러옴)
pwa-runtime sleep-after memo.devnoco.com 300 # 최소화하고 30초 대신 5분 뒤에 메모리를 비움 (0: 비우지 않음)
pwa-runtime move-data D:\Apps                # 앱 데이터(로그인, 캐시)를 D:\Apps\PWA Runtime으로 옮김 (--default: 되돌리기)
pwa-runtime data-location                    # 앱 데이터 위치 보기
pwa-runtime mcp                              # AI 도우미용 MCP 서버 (아래 참고)
pwa-runtime uninstall memo.devnoco.com       # 등록/바로가기만 삭제, 사용자 데이터 유지
pwa-runtime uninstall memo.devnoco.com --purge-data   # 사용자 데이터까지 삭제 (되돌릴 수 없음)
```

- 설치 시 실행 파일이 `%LOCALAPPDATA%\pwa-runtime\bin`에 복사되고, 바로가기는 그 안의 `pwa-launch.exe <app-id>`(콘솔 없는 GUI 실행 파일)를 가리킨다.
- 앱 폴더: `%LOCALAPPDATA%\pwa-runtime\apps\<app-id>\`: `app.json`(등록 정보), `icon.ico`, `update.json`(업데이트 확인 기록), `window.json`(창 위치와 크기). 사용자 데이터는 공유 엔진 폴더 `engine\webview2\EBWebView\WV2Profile_<app-id>`에 있다.
- 앱을 열거나 관리 화면을 열 때 하루에 한 번 manifest를 확인한다. 이름이나 아이콘이 바뀌었으면 관리 화면에 "업데이트"가 뜨고, 사용자가 확인해야 반영된다. 시작 주소와 앱 ID는 바뀌지 않는다. manifest 없이 설치한 웹사이트는 확인하지 않는다. 직접 바꾼 이름과 아이콘(`pwa-runtime rename`, `pwa-runtime icon` 또는 관리 화면)은 업데이트로 바뀌지 않는다.
- 앱 ID는 사이트 호스트 이름에서 만든다. 같은 호스트의 두 앱(경로가 다르거나 `localhost` 포트만 다른 경우)은 ID 하나를 같이 쓴다.

### 런타임 업데이트

```powershell
pwa-runtime self-update --check   # GitHub 최신 릴리스 확인만
pwa-runtime self-update           # 확인 후 받아서 설치
```

- 관리 화면을 열 때 하루에 한 번 GitHub 최신 릴리스를 확인하고, 새 버전이 있으면 알림이 뜬다. 설치는 사용자가 눌러야 한다.
- 받은 zip은 ed25519 서명이 맞아야 설치한다. 실행 파일은 `.old`로 옮겨 둔 뒤 바꾸고, 다음 실행 때 지운다. 이미 떠 있는 앱은 모두 닫았다가 다시 열면 새 버전으로 뜬다.

### 개발용 직접 실행 옵션 (`run`)

| 옵션 | 설명 |
|---|---|
| `--hibernate-after <초>` | 최소화 후 동면까지 대기 시간 (기본 30, 0이면 동면 안 함) |
| `--app-id <id>` | 프로필 디렉터리 이름 (기본: 호스트 이름) |
| `--browser-args <args>` | WebView2 추가 인자 (실험용) |
| `--window-size <WxH>` | 초기 창 크기 (기본 1200x800) |

`run`의 앱 데이터: `%LOCALAPPDATA%\pwa-runtime\dev\<app-id>\webview2` (설치한 앱과 따로 둔다)

## AI 도우미에서 쓰기 (MCP)

`pwa-runtime mcp`는 [Model Context Protocol](https://modelcontextprotocol.io/) 서버다. Claude 같은 AI 도우미가 설치한 앱 목록, 메모리와 디스크 사용량을 보고, 앱을 열고, 최소화한 앱을 재우거나 모두 닫을 수 있다. 앱을 설치할 때는 먼저 Windows 확인 창이 뜨고, 앱 삭제나 데이터 삭제 기능은 없다.

- Claude Code: `claude mcp add pwa-runtime -- pwa-runtime mcp`
- Claude Desktop과 다른 클라이언트: `pwa-runtime.exe`를 전체 경로로, 인자 `mcp`와 함께 실행하는 서버를 추가한다. 예를 들어 `claude_desktop_config.json`에서:
  ```json
  { "mcpServers": { "pwa-runtime": { "command": "C:\\Users\\<사용자>\\AppData\\Local\\pwa-runtime\\bin\\pwa-runtime.exe", "args": ["mcp"] } } }
  ```

도구: `list_apps`, `get_memory`, `get_storage`, `open_app`, `sleep_idle_apps`, `close_all_apps`, `install_app`, 그리고 열린 앱을 읽는 도구들: `read_page`(주소, 제목, 글자), `read_console`(최근 콘솔 메시지와 오류), `read_network`(최근 요청과 상태, 걸린 시간), `list_elements`(보이는 버튼, 링크, 입력칸과 클릭 좌표), `screenshot_app`(창 캡처 PNG), `wait_for`(글자나 요소가 나타나거나 사라질 때까지 기다리기). 페이지에 로그인한 내용이 보일 수 있어서, 관리 창에서 허용한 앱(앱 메뉴 > "AI 사용")만 읽는다. 여기서 앱을 "읽기와 조작"으로 두면 도우미가 앱을 쓸 수도 있다: `click`(버튼이나 링크의 글자, CSS 선택자, 캡처 좌표로), `type_text`, `press_key`, `scroll`, `navigate`, `run_script`. 클릭과 키는 실제 입력으로 들어가고, 조작하는 동안 앱 위쪽에 표시가 뜬다. 내 계정으로 행동하니 필요할 때만 켜 둔다.
## 보안

앱은 신뢰할 수 없는 웹 콘텐츠를 실행하므로 런타임이 페이지가 할 수 있는 일을 제한한다. 시작 URL은 https만(평문 http는 `localhost`만), 최상위 탐색은 http(s)만, 새 창을 여는 링크는 기본 브라우저로(로그인 창처럼 페이지가 크기를 정해 연 팝업만 앱에 남는다), manifest와 아이콘은 https로만 받는다. 브라우저 확장은 URL 설치 요청만 보낼 수 있고, 호스트가 페이지와 manifest를 직접 다시 받아 Windows 확인 창에서 승인을 받은 뒤에만 설치한다.

취약점 신고는 [SECURITY.md](SECURITY.md)를 참고. 런타임과 확장이 무엇을 어디로 보내는지는 [PRIVACY.ko.md](PRIVACY.ko.md)에 정리되어 있다.

## 개발

```powershell
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

기여 방법은 [CONTRIBUTING.md](CONTRIBUTING.md), 변경 기록은 [CHANGELOG.md](CHANGELOG.md)를 참고.

## 배포 (관리자)

1. `crates/*/Cargo.toml`의 version을 올린다.
2. `extension/manifest.json`의 version도 같은 값으로 올린다. 다르면 패키징이 멈춘다.
3. `./scripts/package.ps1`: zip과 서명 파일(`.zip.sig`)을 `dist\`에 만든다. zip에는 라이선스 파일과 `THIRD_PARTY_LICENSES.txt`가 함께 들어가고, 마지막에 설치된 런타임이 신뢰하는 공개 키로 서명을 검사한다. 서명 비밀 키는 `%USERPROFILE%\.pwa-runtime-release\signing.key`에 있다(저장소 밖, 따로 백업). 키를 잃으면 설치된 런타임이 새 릴리스를 받지 못한다.
4. GitHub 릴리스를 `v<version>` 태그로 만들고 `pwa-runtime-<version>-win-x64.zip`과 `.zip.sig`를 올린다.

서명 키를 처음 만들 때만: `cargo run -p release-sign -- keygen crates/installer/src/release_public_key.in`

## 라이선스

[Apache License 2.0](LICENSE-APACHE) 또는 [MIT](LICENSE-MIT) 중 원하는 쪽을 골라 쓸 수 있다.

따로 밝히지 않는 한, 이 프로젝트에 포함되도록 제출한 기여는 Apache-2.0에서 정의한 대로 추가 조건 없이 위 두 라이선스로 제공된다.
