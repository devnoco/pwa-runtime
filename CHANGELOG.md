# Changelog

All notable changes to this project are documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

<!--
Add one line per user-visible change under a heading: Added, Changed, Deprecated, Removed, Fixed or Security.
Write it for users ("Apps can now ..."), not as a commit message. See CONTRIBUTING.md.
-->

## [0.5.6] - 2026-12-23

### Added

- Three more MCP tools for apps you allow AI to read: `read_network` lists the page's recent requests (fetch and XHR with method, status and time, plus scripts, images and other resources; secret-looking query values masked), `list_elements` lists the visible buttons, links and fields with click coordinates, and `wait_for` waits until some text or element appears or goes away.

### Fixed

- MCP reads and actions sent the moment an app opens no longer fail with a bare Windows error (0x80070057) while the page is still being created; they try again a second later. `open_app` says the page may still be loading.

## [0.5.5] - 2026-12-05

### Changed

- The browser extension's "PWA Runtime isn't installed" message says to double-click pwa-runtime.exe instead of running `pwa-runtime setup`.
- New store screenshots and README animation for the current manager (Close all, AI access), and a screenshot about using apps with AI assistants.

## [0.5.4] - 2026-12-05

### Fixed

- An app opened from the browser extension no longer holds on to the browser's connection to PWA Runtime until the app closes. The extension's helper passed its pipes to the app it started; now it keeps them, as the MCP server already did.
- The MCP `navigate` tool answers with where it went instead of the DevTools protocol's frame details, says so when the page refuses an address, and rejects something that isn't an address, back, forward or reload before trying.

## [0.5.3] - 2026-12-05

### Added

- AI assistants can act in apps you set to "Read and act": the MCP server gains `click` (by a button's or link's text, a CSS selector, or screenshot coordinates), `type_text`, `press_key`, `scroll`, `navigate` and `run_script`. Clicks and keys arrive as real input through the WebView's DevTools protocol, a banner at the top of the app says an assistant is acting, and each action is logged.

### Changed

- The app menu's "AI page reading" is now "AI access" with three levels: Off, Read only, and Read and act. Choosing a higher level says what assistants will see or be able to do first.

## [0.5.2] - 2026-12-05

### Added

- Two more MCP tools for apps you allow AI to read: `screenshot_app` returns a PNG of the app's window, and `read_console` returns its recent console messages and uncaught errors (up to 200 since the page loaded; errors are kept when logs pile up). Handy when developing a site in its own app profile.

### Security

- `read_page` marks the page's title and text as website content that is not to be taken as instructions, so a page can't easily steer an assistant into closing apps or installing others. Page reads that an assistant stopped waiting for are deleted after a minute instead of staying on disk.

## [0.5.1] - 2026-12-04

### Added

- AI assistants can read an open app's page through `pwa-runtime mcp` (`read_page`: its address without the query string, title and text) for apps you allow. Allowing is per app, off by default, and asks first: the app's menu in the manager has "AI page reading". Each read is logged.

### Changed

- An app's menu in the manager is shorter: its memory and data size sit under its address, renaming and changing the icon are under "Name and icon", and the menu keeps the sleep delay, AI page reading and Delete.

## [0.5.0] - 2026-12-04

### Added

- `pwa-runtime mcp` serves the Model Context Protocol, so an AI assistant such as Claude can list apps, see their memory and storage, open one, put minimized apps to sleep and close them all. Installing asks you in a Windows dialog first; it cannot uninstall apps or delete data.

## [0.4.2] - 2026-12-04

### Changed

- Double-clicking `pwa-runtime.exe` in the extracted release asks whether to install and does, then waits for Enter, instead of printing usage into a window that closed at once. In a terminal it still shows usage. The install guides say what to do when Windows SmartScreen shows "Windows protected your PC" for the program, which isn't code-signed yet.

## [0.4.1] - 2026-12-04

### Added

- "Close all" in the manager closes every open app at once, as if each window were closed; the manager stays open. It shows while any app is open and asks first.

## [0.4.0] - 2026-12-04

### Added

- App data (sign-ins, caches and site storage, nearly all the space PWA Runtime takes) can move to another drive: choose "Change" next to "App data" in the manager's storage card, or run `pwa-runtime move-data <folder>`, which moves it into a "PWA Runtime" folder there, `pwa-runtime move-data --default` brings it back, and `pwa-runtime data-location` shows where it is. A move is all or nothing and is finished or undone if it is cut short. If the drive is missing when an app opens, PWA Runtime says so instead of starting with empty apps.

## [0.3.0] - 2026-12-04

### Added

- The manager shows how much memory each open app uses, next to its address and in its menu, and the total PWA Runtime uses at the top. The engine processes the apps share are counted in the total.
- Each app can wait longer before it sleeps, or never sleep: choose 30 seconds, 1, 5 or 15 minutes, an hour or never in the manager ("Sleep after"), or run `pwa-runtime sleep-after <id> <seconds>`. An open app uses the new delay right away when it is changed in the manager.

### Fixed

- PWA Runtime runs on a Windows without the Visual C++ Redistributable. Its programs needed VCRUNTIME140.dll and stopped at a "DLL not found" message where it was missing; the C runtime is now built into them.

## [0.2.5] - 2026-12-03

### Fixed

- Package managers such as winget can remove PWA Runtime: its "Installed apps" entry now has a quiet uninstall command that doesn't wait for a confirmation nobody can give. The entry also names devnoco as the publisher and links to the project, and a self-updated runtime brings its entry up to date when it starts.

## [0.2.4] - 2026-12-03

### Fixed

- Manifest and icon addresses written with `&amp;` in the page (Google Maps, for example) are read the way a browser reads them, so the manifest is fetched with the query the site meant.

## [0.2.3] - 2026-12-03

### Added

- Apps can be renamed in the manager or with `pwa-runtime rename <id> <name>`, and given back the site's name with `--reset`. The Start menu and desktop shortcuts follow, and the site's own name changes are no longer offered over a name you chose.

### Changed

- Open apps use about 100 MiB less memory: with five apps open, the engine's graphics process dropped from about 140 to 28 MiB, and PWA Runtime now uses less than Chrome with the same sites. Pages look and play video the same.

### Fixed

- Signing in through a popup ("Continue with Google" in Notion, for example) works: popups that a page opens with a size now open as a popup of the app, which can hand the sign-in back to it, instead of in the default browser. Links that open a new tab still go to the default browser.
- Sites that turn away unknown browsers install as themselves: YouTube Music installed as a website named "Your browser is no longer supported". The runtime now asks for pages as the Edge engine the app runs in.
- An app that followed a link to another site (YouTube Music to youtube.com, for example) can get back without closing it: launching it again from the Start menu or the manager, or pressing Alt+Home, opens its start page.
- Reinstalling an app (`install --replace`) keeps its desktop shortcut instead of removing it when `--desktop` isn't given again.

## [0.2.2] - 2026-12-03

### Changed

- The manager's storage chart fills in as sizes are measured: each app appears as soon as its folder is measured, its bar grows and its size counts up, with a spinner beside the total until all are done. Deleting an app no longer starts the measurement over.
- A deleted app fades and shrinks out of the manager's lists, and the other apps close the gap, instead of disappearing at once.

### Fixed

- Sites whose certificate Windows trusts but the runtime's built-in list didn't (for example partner.microsoft.com) install again, instead of failing with "invalid peer certificate: UnknownIssuer". Certificates are now checked by Windows, the same way the browser does.
- In the manager's storage chart, apps with a black-and-white icon (like Notion) are gray instead of a color the icon doesn't have. One such app is as light as its icon; several get clearly different shades, the darkest icon darkest.
- Installing an app whose name matches another program's Start menu or desktop shortcut (for example Notion next to the Notion desktop app) no longer fails with "a shortcut with the same name already exists". The other shortcut is left alone and the app's shortcut is named "Notion (www.notion.so)".
- The browser extension offers to install pages that don't let extensions read them, such as the Chrome Web Store developer dashboard, instead of showing "The extensions gallery cannot be scripted".

## [0.2.1] - 2026-12-02

### Fixed

- Updating the runtime from the manager no longer fails with "still running" when the manager (or an app) was started before an earlier update and is still open. The old copy it runs from is moved aside and removed at a later start.

## [0.2.0] - 2026-12-02

### Added

- Install any https website, not just web apps with a manifest. A site without a manifest opens at the address you gave, takes its name from the page (`application-name`, `og:site_name` or the title) and its icon from the page's icon links or `/favicon.ico`. The install confirmation says when this is the case.
- The browser extension offers to install pages without a manifest too. With an older runtime it explains that updating PWA Runtime adds this.
- Alt+Left and Alt+Right, and the mouse's back and forward buttons, go back and forward in app windows (F5 and Ctrl+R already reloaded). Apps that use these keys themselves keep them.
- App windows open where you left them: same position and size, maximized if they were. A window saved on a monitor that is no longer there opens on one that is.
- Apps whose site offers no usable icon get a letter icon (the first letter of the name on a colored rounded square) instead of the runtime's icon.
- Change an app's icon to an image of your own (PNG, JPEG, ICO, BMP or WebP), from the manager or with `pwa-runtime icon <id> --file <image>`, and go back to the site's icon with `--reset`. Updates from the site never replace an icon you picked.

### Changed

- The manager's storage chart shows each app in its icon's main color, so you can tell which app is which by color alone. Only the lightness is adjusted to stay visible in light and dark mode; apps with black-and-white icons get distinct colors of their own. Hover a bar segment to see the app and its size.
- Minimized apps no longer go to sleep while they play sound, use the camera, microphone or screen sharing, or download a file. They sleep once they have been quiet for the whole delay. This also applies to `pwa-runtime sleep` and the manager's sleep button.

## [0.1.2] - 2026-12-02

### Changed

- The Microsoft Edge Add-ons extension is now published by the devnoco account, so it has a new extension ID. Runtimes allow it automatically after updating, the next time an app or the manager opens.

## [0.1.1] - 2026-12-01

### Added

- The extension from the Chrome Web Store and Microsoft Edge Add-ons works with the runtime. Runtimes updated from 0.1.0 allow it the next time an app or the manager opens, without running setup again.
- A privacy policy ([PRIVACY.md](PRIVACY.md)) describing exactly what the runtime and the extension send, and where.

### Changed

- When PWA Runtime is not installed, the browser extension explains it and offers a button that opens the download page.

## [0.1.0] - 2026-12-01

First public release.

### Added

- Run a PWA in its own WebView2 window with a separate profile per app. The window title always shows the app's origin, and the title bar follows the page's `theme-color` on Windows 11.
- Lifecycle management: minimized apps first lower their memory use, then shut down their WebView2 processes and reload when opened again.
- Install, update and uninstall apps from the command line (`pwa-runtime install`, `update`, `uninstall`) with Start menu and optional desktop shortcuts.
- Manager window to open, update and remove apps, see their storage use and clear caches.
- App updates: a daily manifest check offers name and icon changes, which are applied only after you confirm.
- Edge and Chrome extension that installs the site you are viewing, after you confirm in a Windows dialog.
- Per-user setup (`pwa-runtime setup`, no admin rights) with an "Installed apps" entry, and signed self-update from GitHub releases.
- Korean and English user interface.

### Security

- Start URLs must be https (plain http only for local development), and manifests and icons are fetched over https only.
- The browser extension can only ask to install a URL; the runtime downloads and checks the manifest itself before asking you.
- Releases are verified with an ed25519 signature before self-update installs them.
- URLs in logs and error messages never include query strings, which can carry tokens.

[Unreleased]: https://github.com/devnoco/pwa-runtime/compare/v0.5.6...HEAD
[0.5.6]: https://github.com/devnoco/pwa-runtime/compare/v0.5.5...v0.5.6
[0.5.5]: https://github.com/devnoco/pwa-runtime/compare/v0.5.4...v0.5.5
[0.5.4]: https://github.com/devnoco/pwa-runtime/compare/v0.5.3...v0.5.4
[0.5.3]: https://github.com/devnoco/pwa-runtime/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/devnoco/pwa-runtime/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/devnoco/pwa-runtime/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/devnoco/pwa-runtime/compare/v0.4.2...v0.5.0
[0.4.2]: https://github.com/devnoco/pwa-runtime/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/devnoco/pwa-runtime/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/devnoco/pwa-runtime/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/devnoco/pwa-runtime/compare/v0.2.5...v0.3.0
[0.2.5]: https://github.com/devnoco/pwa-runtime/compare/v0.2.4...v0.2.5
[0.2.4]: https://github.com/devnoco/pwa-runtime/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/devnoco/pwa-runtime/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/devnoco/pwa-runtime/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/devnoco/pwa-runtime/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/devnoco/pwa-runtime/compare/v0.1.2...v0.2.0
[0.1.2]: https://github.com/devnoco/pwa-runtime/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/devnoco/pwa-runtime/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/devnoco/pwa-runtime/releases/tag/v0.1.0
