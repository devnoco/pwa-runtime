# PWA Runtime 설치 도우미 (Edge / Chrome 확장, MV3)

[English](README.md)

보고 있는 사이트나 웹 앱(PWA)을 버튼 하나로 pwa-runtime 앱으로 설치한다. 확장 프로그램 자체는 앱을 실행하지 않는다.
설치 요청만 로컬 설치 관리자(Native Messaging 호스트)에 전달한다.

## 동작
1. 툴바 버튼을 누르면 현재 탭의 제목과 `<link rel="manifest">`를 읽는다. `activeTab` 권한이라 누른 탭에만 접근한다.
2. 호스트에 `status`를 물어 이미 설치됐는지 확인한다. manifest가 없는 페이지는 런타임 0.2.0 이상(`status`의 `websites: true`)일 때만 설치 버튼을 보여 준다.
3. "앱으로 설치"를 누르면 호스트에 `install`을 보낸다. 이때 넘기는 값은 **쿼리와 해시를 지운 페이지 URL 하나**뿐이다.
4. 호스트가 페이지와 manifest를 직접 다시 받아 검증하고, **Windows 확인 창**에서 사용자가 "예"를 눌러야 설치한다.

## 권한

| 권한 | 용도 |
|---|---|
| `activeTab` | 사용자가 버튼을 누른 탭의 URL 확인 |
| `scripting` | 그 탭에서 manifest 링크와 제목만 읽기 |
| `nativeMessaging` | 로컬 설치 관리자(`com.pwa_runtime.host`)와 통신 |

쿠키, 저장소, 모든 사이트 접근(host permissions) 권한은 요청하지 않는다.

## 스토어에서 설치

먼저 [PWA Runtime](https://github.com/devnoco/pwa-runtime/blob/main/README.ko.md#시작하기)을 설치하고(`pwa-runtime setup`), [Chrome 웹 스토어](https://chromewebstore.google.com/detail/pcmfiffemkedkkpblcnkdcbcohlopaik)나 [Microsoft Edge 추가 기능](https://microsoftedge.microsoft.com/addons/detail/oonmdmokehjlfmgcgiaillllhknpmhee)에서 확장을 추가한다.

## 설치 (개발자 모드)
1. 설치 관리자 빌드: 저장소 루트에서 `cargo build --release`
2. 호스트 등록 (HKCU, Edge와 Chrome):
   ```powershell
   .\target\release\pwa-runtime.exe register-host --extension-id (Get-Content extension\EXTENSION_ID)
   ```
   배포 패키지를 쓰면 `pwa-runtime.exe setup`이 이미 등록한다.
3. Edge `edge://extensions` 또는 Chrome `chrome://extensions`를 연다.
   - **개발자 모드**를 켠다.
   - **압축 풀린 확장 로드**에서 이 `extension` 폴더를 고른다.
4. 로드된 확장 ID가 `EXTENSION_ID` 파일 값과 같은지 확인한다. manifest의 `key`로 고정돼 있다.

등록 해제: `pwa-runtime unregister-host`

## 확장 ID / 키
- `manifest.json`의 `key`는 공개 키다. `tools/gen-key.mjs`로 만들었고, 개인 키는 저장하지 않았다.
- 스토어에 배포하거나 .crx로 패키징하려면 키를 새로 발급해 따로 관리해야 한다.
