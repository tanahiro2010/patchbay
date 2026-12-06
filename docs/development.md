# Development

Requires an Apple silicon Mac running macOS 26 or later and Nix. The local app has an ad-hoc signature.

```nu
nix build .#app
^open (realpath result)
```

Enter `nix develop` to load the pinned Rust toolchain and install the Git hooks. If you use direnv, run `direnv allow` once. The hooks run formatting and Gitleaks and check Conventional Commit titles. The PR title check uses the same validator.

```nu
just ci-check
just ci-build
```

Crane caches Rust dependencies and the hardware workspace crates. Hawk uses the matching Rust driver. Blacksmith also runs Hestia cache GC daily with a manual dry-run option.

## Picker tests

The Rune fixture suite checks layout, drag and keyboard ordering, visibility, volume, brightness, Bluetooth and the activity popup.

```nu
nix build --no-link .#checks.aarch64-darwin.picker
```

This check builds a separate executable with Rune's offscreen tooling enabled. For iteration from the development shell, run `nu scripts/check-picker.nu` against the debug build. The README screenshots come from Rune fixtures.

Native E2E drives the packaged nightly bundle with `agent-desktop` and `--fixture-audio`. Grant Accessibility and Screen Recording access on the test Mac. Close any running Device Switcher copy before running the native test. CI uses a separate Blacksmith job and links the screenshots, recording and accessibility logs from the pull request.

```nu
nix shell --inputs-from . llm-agents#agent-desktop nixpkgs#ffmpeg nixpkgs#coreutils --command just e2e result --record
```

Add native scenarios in `scripts/e2e` and call them from `scripts/e2e.nu`. Match accessible properties for assertions and use a clickable reference only when sending an action.

## Packaging and licences

`just bundle-archive` copies the Nix app into a portable tarball. `just package-release nightly` produces a local ZIP and DMG. See [Releasing](releasing.md) for the signed nightly and stable workflows.

The Nix bundle carries the third-party notices and m1ddc licence in `Contents/Resources`. `deny.toml` governs Cargo licences and `packaging/third-party.toml` records copyright notices for vendored code and assets.
