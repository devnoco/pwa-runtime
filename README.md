# PWA Runtime

[한국어](README.ko.md)

**Web apps as Windows apps that give their memory back when you're not using them.**

Install any website or Progressive Web App (PWA) as an app of its own: a Start menu entry, its own window and its own sign-ins, apart from your browser. Minimize it, and half a minute later it goes to sleep and Windows gets its memory back. Open it again and it loads the page you were on.

![The PWA Runtime manager: as apps are minimized they go to sleep, and the memory PWA Runtime uses drops from 747 MB to 380 MB](docs/images/manager-sleep-en.gif)

| Seven web apps (YouTube, Google Maps, Excalidraw and more) | PWA Runtime | Chrome | Edge |
|---|---:|---:|---:|
| In use | 974 MiB | 1,045 MiB | 1,623 MiB |
| A minute after minimizing | **4 MiB** | 1,006 MiB | 1,562 MiB |

Measured on one laptop with the same sites in each, from empty profiles. Method, opening times and limits: [Benchmarks](docs/benchmarks/README.md).

It pays off most when something else needs the memory, like a local AI model, an Android build or emulator, or a big compile: keep your web apps open, minimize them, and they make room.

## Get started

1. Download `pwa-runtime-<version>-win-x64.zip` from the [latest release](https://github.com/devnoco/pwa-runtime/releases/latest) and extract it.
2. Double-click `pwa-runtime.exe` and answer the question, or open PowerShell in that folder and run:
   ```powershell
   .\pwa-runtime.exe setup        # per-user, no admin rights needed
   ```
   If a blue "Windows protected your PC" window appears on the double-click, choose "More info" and then "Run anyway". The program isn't code-signed yet, so Windows doesn't recognize it.
3. Install an app: add the browser button from the [Chrome Web Store](https://chromewebstore.google.com/detail/pcmfiffemkedkkpblcnkdcbcohlopaik) or [Microsoft Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/oonmdmokehjlfmgcgiaillllhknpmhee) and choose "Install as app" on the site, or run in a new terminal:
   ```powershell
   pwa-runtime install --url https://memo.devnoco.com/
   ```

Needs Windows 10/11 (x64) and the WebView2 Runtime, which Windows 11 includes. To remove it, use Settings > Apps > Installed apps > PWA Runtime, or run `pwa-runtime setup --uninstall` (add `--purge-apps` to delete app data too).

## What you get

- **Apps of their own**: each app opens from the Start menu in its own window, with its own sign-ins and data. Sites without a web app manifest install too, with the page's title and icon.
- **Sleep when minimized**: a minimized app sleeps after 30 seconds and its WebView2 processes stop; when every app sleeps, the engine stops too. Apps that are playing sound, using the camera, microphone or screen sharing, or downloading a file stay awake until they finish.
- **A manager**: open apps or close them all at once, see how much memory each open app uses, choose how soon each app sleeps, apply name and icon updates from the site, rename an app or change its icon, see the storage each app uses, clear caches, and move app data to another drive.
- **Keys for the missing toolbar**: Alt+Left/Right and the mouse's back and forward buttons go back and forward, F5 reloads, and Alt+Home returns to the app's start page.
- **You stay in control**: the window title always shows which site the app comes from, and nothing installs without your confirmation.
- **Small and open**: built on WebView2, the engine Windows already has; signed self-updates; MIT or Apache-2.0.

## Good to know

- A sleeping app loads its page again when you open it, which takes about as long as opening it the first time (0.4 to 1.3 seconds in the benchmarks).
- If you keep Chrome or Edge open all day anyway, apps installed from it share the browser's processes, while PWA Runtime runs an engine of its own. The saving then comes from apps that sleep.

## Setup details

`setup` places the binaries in `%LOCALAPPDATA%\pwa-runtime\bin`, adds that folder to the user PATH, registers the browser extension host (Edge/Chrome), registers the runtime under "Installed apps", and checks for the WebView2 Runtime.
For the browser extension, see [`extension/README.md`](extension/README.md).

To build from source you need Rust (MSVC toolchain) and Visual Studio Build Tools (C++ x64 tools + Windows SDK).

## Usage

Building from source (see [Setup details](#setup-details)):

```powershell
cargo build --release
.\target\release\pwa-runtime.exe doctor
.\target\release\pwa-runtime.exe inspect --url https://memo.devnoco.com/
.\target\release\pwa-runtime.exe run --url https://memo.devnoco.com/ --hibernate-after 30
```

### Installed apps (Start menu)

```powershell
.\target\release\pwa-runtime.exe install --url https://memo.devnoco.com/   # asks before installing (--desktop: add a desktop shortcut)
pwa-runtime list
pwa-runtime info memo.devnoco.com
pwa-runtime launch memo.devnoco.com          # run from a console (shows logs)
pwa-runtime update                           # check installed apps for name/icon changes and apply after confirming (--check: report only)
pwa-runtime manager                          # open the manager window
pwa-runtime rename memo.devnoco.com "My notes"   # rename the app and its shortcuts (--reset: back to the site's name)
pwa-runtime icon memo.devnoco.com --file logo.png   # use your own icon (--reset: back to the site's icon)
pwa-runtime sleep                            # free memory used by minimized apps now (they reload when opened)
pwa-runtime sleep-after memo.devnoco.com 300 # sleep 5 minutes after minimizing instead of 30 s (0: never)
pwa-runtime move-data D:\Apps                # move app data (sign-ins, caches) into D:\Apps\PWA Runtime (--default: back)
pwa-runtime data-location                    # show where app data is
pwa-runtime mcp                              # MCP server for AI assistants (see below)
pwa-runtime uninstall memo.devnoco.com       # remove registration and shortcuts, keep user data
pwa-runtime uninstall memo.devnoco.com --purge-data   # also delete user data (cannot be undone)
```

- Installing copies the binaries to `%LOCALAPPDATA%\pwa-runtime\bin`. Shortcuts point to `pwa-launch.exe <app-id>`, a GUI launcher with no console window.
- Per-app folder: `%LOCALAPPDATA%\pwa-runtime\apps\<app-id>\` holds `app.json` (registration), `icon.ico`, `update.json` (last update check) and `window.json` (window position and size). User data lives in the shared engine folder, `engine\webview2\EBWebView\WV2Profile_<app-id>`.
- Once a day, opening an app or the manager re-checks the app's manifest. If the name or icon changed, the manager shows an "Update" button, and nothing changes until you confirm. The start URL and app ID never change. Websites installed without a manifest are not checked. A name or icon you set yourself (`pwa-runtime rename`, `pwa-runtime icon` or the manager) is never replaced.
- The app ID is derived from the site's host name. Two apps on the same host (for example different paths, or different `localhost` ports) share one ID.

### Runtime updates

```powershell
pwa-runtime self-update --check   # only check the latest GitHub release
pwa-runtime self-update           # check, download and install
```

- Once a day, opening the manager checks the latest GitHub release and shows a notice if a newer version exists. Installing always needs a click.
- A downloaded release is installed only if its ed25519 signature verifies. The running binaries are moved aside to `.old` and removed on the next start. Apps that are already open switch to the new version after all of them are closed and reopened.

### Developer options for `run`

| Option | Description |
|---|---|
| `--hibernate-after <seconds>` | Time after minimizing before hibernating (default 30, 0 disables) |
| `--app-id <id>` | Profile directory name (default: host name) |
| `--browser-args <args>` | Extra WebView2 arguments (experimental) |
| `--window-size <WxH>` | Initial window size (default 1200x800) |

App data for `run`: `%LOCALAPPDATA%\pwa-runtime\dev\<app-id>\webview2` (separate from installed apps)

## Use it from an AI assistant (MCP)

`pwa-runtime mcp` is a [Model Context Protocol](https://modelcontextprotocol.io/) server, so an assistant such as Claude can list your apps, see how much memory and disk they use, open one, put minimized apps to sleep or close them all. Installing an app shows you a Windows dialog first, and nothing it offers uninstalls apps or deletes data.

- Claude Code: `claude mcp add pwa-runtime -- pwa-runtime mcp`
- Claude Desktop and other clients: add a server that runs `pwa-runtime.exe` with the argument `mcp`, using the full path, for example in `claude_desktop_config.json`:
  ```json
  { "mcpServers": { "pwa-runtime": { "command": "C:\\Users\\<you>\\AppData\\Local\\pwa-runtime\\bin\\pwa-runtime.exe", "args": ["mcp"] } } }
  ```

Tools: `list_apps`, `get_memory`, `get_storage`, `open_app`, `sleep_idle_apps`, `close_all_apps`, `install_app`, and some that read an open app: `read_page` (address, title and text), `read_console` (recent console messages and errors), `read_network` (recent requests with status and time), `list_elements` (visible buttons, links and fields with click coordinates), `screenshot_app` (a PNG of the window) and `wait_for` (wait until some text or element appears or goes away). They work only for apps you allow in the manager (the app's menu > "AI access"), because the page may show what you're signed in to. Set an app to "Read and act" there and assistants can also use it: `click` (by the text on a button or link, a CSS selector, or screenshot coordinates), `type_text`, `press_key`, `scroll`, `navigate` and `run_script`. Clicks and keys arrive as real input, and a banner at the top of the app shows while an assistant acts. They act as you, so keep it on only while you need it.
## Security

Apps run untrusted web content, so the runtime limits what a page can do: start URLs must be https (plain http only for `localhost`), top-level navigation is limited to http(s), links that open a new window go to your default browser (only popups a page opens with a size, such as sign-in windows, stay with the app), and manifests and icons are fetched over https only. The browser extension can only ask to install a URL; the native host re-downloads the page and its manifest itself and installs only after you confirm in a Windows dialog.

To report a vulnerability, see [SECURITY.md](SECURITY.md). What the runtime and the extension send, and where, is described in [PRIVACY.md](PRIVACY.md).

## Development

```powershell
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for how to contribute, and [CHANGELOG.md](CHANGELOG.md) for release notes.

## Releasing (maintainers)

1. Bump `version` in `crates/*/Cargo.toml`. On a minor or major bump, also bump the `version` of the `pwa-runtime-*` dependencies between the crates, or Cargo won't resolve them.
2. Bump `version` in `extension/manifest.json` to the same version; packaging stops if they differ.
3. Run `./scripts/package.ps1`. It writes the zip and its signature (`.zip.sig`) to `dist\`, with the license files and `THIRD_PARTY_LICENSES.txt` inside the zip, and checks the signature against the public key installed runtimes trust. The signing key lives outside the repository at `%USERPROFILE%\.pwa-runtime-release\signing.key`; keep a separate backup. If the key is lost, installed runtimes cannot accept new releases.
4. Create a GitHub release tagged `v<version>` and upload `pwa-runtime-<version>-win-x64.zip` and its `.zip.sig`.

First-time key setup only: `cargo run -p release-sign -- keygen crates/installer/src/release_public_key.in`

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
