# PWA Runtime install helper (Edge / Chrome extension, MV3)

[한국어](README.ko.md)

Installs the website or web app (PWA) you are looking at as a pwa-runtime app with one click. The extension never runs apps itself;
it only passes the install request to the local installer (a native messaging host).

## How it works
1. Clicking the toolbar button reads the current tab's title and `<link rel="manifest">`. With the `activeTab` permission, it can only access the tab you clicked in.
2. It asks the host for `status` to see whether the app is already installed. Pages without a manifest get an install button only from runtime 0.2.0 or later (`websites: true` in `status`).
3. Clicking "Install as app" sends `install` to the host. The only value sent is **the page URL with its query and hash removed**.
4. The host downloads and validates the page and its manifest itself, and installs only after you click "Yes" in a **Windows confirmation dialog**.

## Permissions

| Permission | Used for |
|---|---|
| `activeTab` | Reading the URL of the tab where you clicked the button |
| `scripting` | Reading only the manifest link and title in that tab |
| `nativeMessaging` | Talking to the local installer (`com.pwa_runtime.host`) |

It does not ask for cookies, storage, or access to all sites (host permissions).

## Install from a store

Install [PWA Runtime](https://github.com/devnoco/pwa-runtime#get-started) first (`pwa-runtime setup`), then add the extension from the [Chrome Web Store](https://chromewebstore.google.com/detail/pcmfiffemkedkkpblcnkdcbcohlopaik) or [Microsoft Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/oonmdmokehjlfmgcgiaillllhknpmhee).

## Install (developer mode)
1. Build the installer: `cargo build --release` in the repository root.
2. Register the host (HKCU, Edge and Chrome):
   ```powershell
   .\target\release\pwa-runtime.exe register-host --extension-id (Get-Content extension\EXTENSION_ID)
   ```
   With a release package, `pwa-runtime.exe setup` already does this.
3. Open `edge://extensions` in Edge or `chrome://extensions` in Chrome.
   - Turn on **Developer mode**.
   - Choose **Load unpacked** and select this `extension` folder.
4. Check that the loaded extension ID matches the `EXTENSION_ID` file. It is fixed by the `key` in the manifest.

Unregister: `pwa-runtime unregister-host`

## Extension ID and key
- The `key` in `manifest.json` is a public key, created with `tools/gen-key.mjs`. No private key was saved.
- Publishing to a store or packaging as .crx needs a new key, managed separately.
