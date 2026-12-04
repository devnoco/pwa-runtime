# 스토어 등록 정보

[English](LISTING.md)

Chrome 웹 스토어와 Microsoft Edge 애드온 제출에 쓰는 문구와 답변. `scripts/package.ps1`이 만든 `dist\pwa-runtime-extension-<버전>-store.zip`을 올린다(`key`가 없어서 스토어마다 확장 ID를 새로 정한다).

## 기본 정보

| 항목 | 값 |
|---|---|
| 이름 | PWA Runtime 설치 도우미 (`_locales`에서 가져옴, 영어: PWA Runtime Installer) |
| 요약 (최대 132자) | 보고 있는 사이트나 웹 앱(PWA)을 Windows 앱으로 설치해요. 시작 메뉴에서 브라우저와 따로 열려요. |
| 카테고리 | Chrome: 도구 · Edge: 생산성 |
| 언어 | 영어(기본), 한국어 |
| 홈페이지 | https://github.com/devnoco/pwa-runtime |
| 지원 | https://github.com/devnoco/pwa-runtime/issues |
| 개인정보 처리방침 | https://github.com/devnoco/pwa-runtime/blob/main/PRIVACY.ko.md |
| 아이콘 | `extension/icons/icon-128.png` |
| 스크린샷 (1280×800) | `extension/store/screenshots/*-ko.png` (한국어 등록정보), `*-en.png` (영어 등록정보) |
| 작은 프로모션 타일 (440×280) | `extension/store/promo/small-tile-ko.png` (영어: `small-tile-en.png`) |

모든 이미지는 스토어 요구대로 알파 없는 24비트 PNG다.

## 자세한 설명 (한국어)

```
보고 있는 사이트를 내 PC 앱처럼 쓸 수 있어요.

툴바 버튼을 누르고 "앱으로 설치"를 고르면 끝이에요. 웹 앱(PWA)은 자기 이름과 아이콘으로 설치되고 일반 사이트는 페이지 제목과 아이콘으로 설치돼요. 설치한 앱은 시작 메뉴에서 브라우저와 상관없이 따로 열려요. 로그인과 데이터도 앱마다 따로 보관돼요.

앱은 PWA Runtime에서 실행돼요. Windows에 들어 있는 WebView2 엔진을 쓰는 작은 오픈소스 프로그램이에요. 최소화한 앱은 메모리를 비우고, 다시 열면 페이지를 새로 불러와요.

관리 창에서 앱마다 쓰는 메모리와 저장 공간을 보고, 열린 앱을 한 번에 닫고, 캐시를 정리할 수 있어요. 공간이 부족하면 앱 데이터를 다른 드라이브로 옮길 수도 있어요. Claude 같은 AI 도우미를 연결(MCP)하면 앱마다 허락한 만큼 앱을 읽고 조작할 수도 있어요.

같은 PC에 PWA Runtime이 있어야 해요. 아직 없으면 확장이 내려받는 곳을 알려 주고, pwa-runtime.exe를 더블클릭하면 설치돼요.
https://github.com/devnoco/pwa-runtime/releases/latest

개인정보를 지켜요
• 버튼을 누른 탭에서만 동작해요.
• 페이지 주소(쿼리 제외)는 내 PC의 PWA Runtime으로만 가요. 어떤 서버로도 보내지 않아요.
• 설치할 때마다 Windows 확인 창에서 직접 허락해요.
• 계정도 분석도 추적도 없어요.
• 소스 코드는 모두 공개돼 있어요. https://github.com/devnoco/pwa-runtime
```

## 단일 목적 · 권한 사용 이유 · 데이터 사용 · 심사자 안내

스토어 심사는 영어로 진행되므로 [LISTING.md](LISTING.md)의 해당 절을 그대로 쓴다.

## 스토어 확장 ID

스토어마다 확장 ID가 따로 정해진다. 런타임은 개발용 ID와 함께 이 ID들을 기본으로 허용한다(`crates/installer/src/setup.rs`의 `STORE_EXTENSION_IDS`).

| 스토어 | 확장 ID |
|---|---|
| Chrome 웹 스토어 | `pcmfiffemkedkkpblcnkdcbcohlopaik` |
| Microsoft Edge 애드온 | `oonmdmokehjlfmgcgiaillllhknpmhee` |

새 스토어에 올릴 때는 그 ID를 여기에 넣고 런타임을 배포한 다음에 심사를 제출해야, 심사자가 안내 2단계를 따라 했을 때 확장이 동작한다.
