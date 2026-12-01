# 스토어 등록 정보

[English](LISTING.md)

Chrome 웹 스토어와 Microsoft Edge 애드온 제출에 쓰는 문구와 답변. `scripts/package.ps1`이 만든 `dist\pwa-runtime-extension-<버전>-store.zip`을 올린다(`key`가 없어서 스토어마다 확장 ID를 새로 정한다).

## 기본 정보

| 항목 | 값 |
|---|---|
| 이름 | PWA Runtime 설치 도우미 (`_locales`에서 가져옴, 영어: PWA Runtime Installer) |
| 요약 (최대 132자) | 지금 보고 있는 웹 앱(PWA)을 브라우저 없이 실행되는 Windows 앱으로 설치합니다. |
| 카테고리 | Chrome: 도구 · Edge: 생산성 |
| 언어 | 영어(기본), 한국어 |
| 홈페이지 | https://github.com/devnoco/pwa-runtime |
| 지원 | https://github.com/devnoco/pwa-runtime/issues |
| 개인정보 처리방침 | https://github.com/devnoco/pwa-runtime/blob/main/PRIVACY.ko.md |
| 아이콘 | `extension/icons/icon-128.png` |
| 스크린샷 (1280×800) | `extension/store/screenshots/*.png` |

## 자세한 설명 (한국어)

```
보고 있는 웹 앱을 진짜 Windows 앱으로 바꿔 줍니다.

툴바에 버튼이 생깁니다. Progressive Web App인 사이트에서 버튼을 누르고 "데스크톱 앱으로 설치"를 고르면, 그 앱이 브라우저와 분리된 자기 창으로 시작 메뉴에서 열리고 로그인과 데이터도 따로 보관됩니다.

앱은 Windows에 이미 들어 있는 WebView2 엔진을 쓰는 작은 오픈소스 프로그램 PWA Runtime에서 실행됩니다. 최소화한 앱은 메모리를 비웠다가 다시 열면 깨어납니다.

같은 PC에 PWA Runtime이 필요합니다. 설치되어 있지 않으면 확장이 설치 방법을 알려 줍니다:
https://github.com/devnoco/pwa-runtime/releases/latest

개인정보를 지키도록 만들었습니다:
• 버튼을 눌렀을 때, 그 탭에서만 동작합니다.
• 페이지 주소(쿼리 제외)를 내 컴퓨터의 PWA Runtime으로만 보내고, 어떤 서버로도 보내지 않습니다.
• 모든 설치는 Windows 확인 창에서 직접 승인합니다.
• 계정, 분석, 추적이 없습니다. 오픈소스: https://github.com/devnoco/pwa-runtime
```

## 단일 목적 · 권한 사용 이유 · 데이터 사용 · 심사자 안내

스토어 심사는 영어로 진행되므로 [LISTING.md](LISTING.md)의 해당 절을 그대로 쓴다.

## 첫 업로드 뒤

스토어마다 확장 ID가 정해진다. 두 ID를 네이티브 메시징 호스트의 기본 허용 목록(`crates/installer/src/setup.rs`)에 넣고 런타임을 배포한 다음에 심사를 제출해야, 심사자가 안내 2단계를 따라 했을 때 확장이 동작한다.
