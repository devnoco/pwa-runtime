<!--
The pull request title becomes the commit on main (squash merge), so write it as a Conventional Commit:
  fix(installer): keep https when following redirects
See CONTRIBUTING.md for types and scopes.
-->

## What and why

<!-- What does this change, and why is it needed? Link the issue it fixes, e.g. "Fixes #12". -->

## How it was tested

<!-- Tests you added or ran, and anything you checked by hand (which app, which browser). -->

## Checklist

- [ ] `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass
- [ ] Behavior changes come with tests, especially for input from websites, manifests or the browser extension
- [ ] User-visible changes have a line under **Unreleased** in `CHANGELOG.md`
- [ ] UI text is updated in both Korean and English
- [ ] Docs are updated in both `README.md` and `README.ko.md` (if they change)
