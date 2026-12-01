# Privacy Policy

[한국어](PRIVACY.ko.md)

Effective date: 2026-12-01

pwa-runtime and its browser extension ("PWA Runtime Installer") are open-source software that runs entirely on your computer. **We do not collect, store, sell or share any personal data. There is no account, no analytics and no telemetry.**

This page explains exactly what each part reads, where it goes, and how to remove it.

## Browser extension (Edge / Chrome)

The extension does nothing until you click its toolbar button. When you do:

| What it reads | Why | Where it goes |
|---|---|---|
| The address, title and icon of the tab you clicked in (`activeTab`) | To show which site you are about to install | Shown in the popup only |
| The page's `<link rel="manifest">` address and title (`scripting`) | To check whether the page is an installable web app | Shown in the popup only |
| The page address, **with query string and fragment removed** | To ask the local pwa-runtime program whether it can install the site, and to install it when you confirm | Sent to the pwa-runtime program on **your own computer** through native messaging (`nativeMessaging`). It never leaves your computer through the extension. |

- The extension keeps one setting in the browser's local storage: whether you want a desktop shortcut too.
- It never reads cookies, passwords, form data or page content beyond the manifest link and title, and it has no access to other tabs or sites.
- The only network request the popup makes is loading the site's icon to display it, the same way the browser itself does.

## pwa-runtime (the Windows program)

pwa-runtime connects directly to the following, and nowhere else:

- **The sites you install**, to download their page, web app manifest and icons, and once a day to check whether an installed app's name or icon changed. Requests carry the user agent `pwa-runtime/<version>`.
- **GitHub** (`api.github.com`, `github.com`), at most once a day, to check for a new pwa-runtime release, and to download it if you choose to update.

Everything else stays on your computer, under `%LOCALAPPDATA%\pwa-runtime`:

- The list of installed apps and their icons.
- Each app's own browsing data (sign-ins, cookies, offline data), kept in a separate profile per app, exactly like a browser profile. The site you install receives this data only as it would in a normal browser.
- Log files, used only for troubleshooting. Addresses in them have query strings removed, because those can contain tokens.

App windows are displayed by Microsoft Edge WebView2, which is part of Windows. Its own handling of data is covered by [Microsoft's privacy statement](https://privacy.microsoft.com/privacystatement).

## Removing your data

- Remove one app and its data: in the manager choose the app, then **Delete** with "Also delete saved data", or run `pwa-runtime uninstall <app-id> --purge-data`.
- Remove pwa-runtime and all app data: run `pwa-runtime setup --uninstall --purge-apps`, or uninstall it from Settings > Apps > Installed apps.
- Remove the extension from your browser's extensions page; its one setting is deleted with it.

## Changes

Changes to this policy are made in this file, and its history is public in the repository.

## Contact

Questions: [open an issue](https://github.com/devnoco/pwa-runtime/issues). Security problems: [report them privately](https://github.com/devnoco/pwa-runtime/security/advisories/new).
