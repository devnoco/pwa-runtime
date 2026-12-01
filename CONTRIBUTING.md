# Contributing

Thanks for your interest in pwa-runtime. Bug reports, fixes, documentation and ideas are all welcome. Korean or English are both fine.

## Before you start

- **Bugs**: open an issue with your Windows version, `pwa-runtime --version`, the site URL (if it is public), and steps to reproduce. `pwa-runtime doctor` output helps.
- **Features**: please open an issue first, so we can agree on the approach before you spend time on code.
- **Security issues**: do not open a public issue. See [SECURITY.md](SECURITY.md).

## Building

Requirements: Windows 10/11, Rust (MSVC toolchain), Visual Studio Build Tools (C++ x64 tools + Windows SDK), and the WebView2 Runtime.

```powershell
cargo build
cargo run --bin pwa-runtime -- run --url https://memo.devnoco.com/
```

Layout:

| Path | What it is |
|---|---|
| `crates/runtime` | App windows, WebView2, lifecycle (idle/hibernate), navigation policy |
| `crates/installer` | Install/uninstall, manifests and icons, shortcuts, self-update, native messaging host |
| `crates/manager` | Manager window (Rust commands + `ui/` HTML/CSS/JS) |
| `crates/cli` | `pwa-runtime`, `pwa-launch` and `pwa-native-host` binaries |
| `extension` | Edge/Chrome extension (Manifest V3) |
| `tools/release-sign` | Release signing tool (maintainers only) |

## Pull requests

1. Keep each pull request to one change. Small is easier to review.
2. Before pushing, run:
   ```powershell
   cargo fmt --all
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```
   CI runs the same checks on Windows.
3. Add or update tests for behavior changes, especially anything that handles input from websites, manifests or the browser extension.
4. If users would notice the change, add a line under **Unreleased** in [CHANGELOG.md](CHANGELOG.md).
5. Write commit messages in English, following [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) (see below).

## Commit messages

```
<type>(<scope>): <summary>

<body: what changed and why, wrapped at 72 columns (optional)>

<footer: BREAKING CHANGE: ..., Fixes #123 (optional)>
```

- **type**: `feat` (user-visible feature), `fix` (bug fix), `docs`, `refactor` (no behavior change), `perf`, `test`, `build` (Cargo, packaging scripts), `ci`, `chore` (anything else).
- **scope** (optional): the part you touched: `runtime`, `installer`, `manager`, `cli`, `extension`, `native-host`, `self-update`, `release`.
- **summary**: imperative mood, lower case, no period, about 70 characters at most. Say what the change does, not how.
- A change that breaks existing installs or command-line usage gets `!` after the type/scope and a `BREAKING CHANGE:` footer.

Examples:

```
fix(installer): keep https when following redirects
feat(manager): show disk usage per app
docs: add English README
refactor(runtime)!: rename the hub state file

BREAKING CHANGE: the manager of 0.1.x cannot read the new file name.
```

Pull requests are squash-merged, so the pull request title should follow the same format; it becomes the commit on `main`.

## Comments and language

- Code comments, commit messages, log messages and error messages are in English.
- English is the default. Every document has an English version without a language suffix; a Korean translation sits next to it with a `.ko` suffix (`README.md` and `README.ko.md`, `extension/README.md` and `extension/README.ko.md`). Link the two versions to each other at the top, and update both in the same change.
- User-facing UI text is in both Korean and English (see below).
- Comment *why*, not *what*: constraints, security reasons, behavior observed in WebView2 or Windows. Don't add comments that repeat the code.
- Every `unsafe` block gets a `// SAFETY:` comment.

## UI text

UI text lives in `crates/manager/ui/scripts/i18n/{ko,en}.js` and `extension/_locales`. Please update both languages; a test checks that the Korean and English catalogs have the same keys.

## License

By contributing, you agree that your contributions are dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), the same as the project, without any additional terms or conditions.
