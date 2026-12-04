# Store listing

[한국어](LISTING.ko.md)

Text and answers for the Chrome Web Store and Microsoft Edge Add-ons submissions. Upload `dist\pwa-runtime-extension-<version>-store.zip` (made by `scripts/package.ps1`; it has no `key`, so each store assigns its own extension ID).

## Basics

| Field | Value |
|---|---|
| Name | PWA Runtime Installer (from `_locales`, Korean: PWA Runtime 설치 도우미) |
| Summary (max 132 chars) | Install the website or web app (PWA) you're viewing as a Windows app that runs without the browser. |
| Category | Chrome: Tools · Edge: Productivity |
| Languages | English (default), Korean |
| Homepage | https://github.com/devnoco/pwa-runtime |
| Support | https://github.com/devnoco/pwa-runtime/issues |
| Privacy policy | https://github.com/devnoco/pwa-runtime/blob/main/PRIVACY.md |
| Icon | `extension/icons/icon-128.png` |
| Screenshots (1280×800) | `extension/store/screenshots/*-en.png` (English listing), `*-ko.png` (Korean listing) |
| Small promo tile (440×280) | `extension/store/promo/small-tile-en.png` (Korean: `small-tile-ko.png`) |

All images are 24-bit PNG without alpha, as the stores require.

## Detailed description (English)

```
Turn the site you're looking at into a real Windows app.

PWA Runtime Installer adds a button to your toolbar. On any https site, click it and choose "Install as app". Progressive Web Apps install with their own name and icon; other sites use the page's title and icon. The app then opens in its own window from the Start menu, separate from your browser, with its own sign-ins and data.

The apps run in PWA Runtime, a small open-source program for Windows that uses the WebView2 engine already built into Windows. Minimized apps release their memory and wake up again when you open them.

Its manager shows the memory and storage each app uses, closes all apps at once, clears caches, and can move app data to another drive when space runs low. AI assistants such as Claude can connect to it (MCP) to read and use your apps, only as far as you allow for each one.

Requires PWA Runtime on the same PC. If it isn't installed, the extension points you to it; double-click pwa-runtime.exe to install:
https://github.com/devnoco/pwa-runtime/releases/latest

Private by design:
• Works only when you click the button, and only on that tab.
• Sends the page address (without query string) to PWA Runtime on your own computer, nothing to any server.
• Every install is confirmed by you in a Windows dialog.
• No account, no analytics, no tracking. Open source: https://github.com/devnoco/pwa-runtime
```

## Single purpose

```
Install the website or Progressive Web App open in the current tab as a standalone Windows app, by handing its address to the PWA Runtime program installed on the user's computer.
```

## Permission justifications

| Permission | Justification |
|---|---|
| `activeTab` | When the user clicks the toolbar button, the extension reads the address, title and icon of that one tab to show which site will be installed. It has no access to any other tab or site. |
| `scripting` | Injects a small read-only function into the clicked tab to read the page's `<link rel="manifest">` address and title, which is how it knows whether the page is a web app or a plain website. It never changes the page. |
| `nativeMessaging` | Sends the page address to the PWA Runtime program on the user's computer (host `com.pwa_runtime.host`), which downloads the manifest itself and installs the app after the user confirms in a Windows dialog. This is the extension's only purpose. |

Host permissions: none. Remote code: **No**, all code is in the package.

## Privacy practices (data use)

- Data collected: declare **Web history** (the address and title of the tab the user clicks the button on) and **Website content** (the page's manifest link and title, read to tell a web app from a plain website). Both are used only to install that site, are sent only to the local PWA Runtime program, and never leave the computer through the extension.
- Certify: not sold to third parties; not used or transferred for purposes unrelated to the single purpose; not used to determine creditworthiness or for lending.

## Notes for reviewers

```
No account or credentials are needed. This extension depends on the PWA Runtime program, which must be installed on the same Windows PC.

1. Download pwa-runtime-<version>-win-x64.zip from https://github.com/devnoco/pwa-runtime/releases/latest and extract it.
2. In that folder run:  .\pwa-runtime.exe setup   (per-user, no admin rights)
   setup registers the native messaging host for this extension's store ID.
3. Open https://memo.devnoco.com/ (an installable PWA) and click the extension button.
4. Click "Install as app" and confirm the Windows dialog. The app appears in the Start menu and opens in its own window.
5. Sites without a web app manifest install too, for example https://news.ycombinator.com/ (named after the page title).
6. Without step 2, the popup explains that PWA Runtime is missing and offers a download button.

Remove it with: pwa-runtime setup --uninstall --purge-apps
```

## Store extension IDs

Each store assigns its own extension ID. The runtime allows them by default (`STORE_EXTENSION_IDS` in `crates/installer/src/setup.rs`), next to the development ID:

| Store | Extension ID |
|---|---|
| Chrome Web Store | `pcmfiffemkedkkpblcnkdcbcohlopaik` |
| Microsoft Edge Add-ons | `oonmdmokehjlfmgcgiaillllhknpmhee` |

A new store listing needs its ID added there and a runtime release before the extension is submitted for review, so that step 2 above works for the reviewer.
