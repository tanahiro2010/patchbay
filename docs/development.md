# Development

Requires an Apple silicon Mac running macOS 26 or later and Nix. The local build runs without a Developer ID signature or notarisation.

```sh
nix build .#app
open "$(realpath result)"
```

Enter `nix develop` to load the pinned Rust toolchain and install the `hk` Git hooks. If you use direnv, run `direnv allow` once. The hooks run formatting and Gitleaks before committing, validate commit titles, and check formatting before pushing.

```sh
just ci-check
just ci-build
just hawk
```

The release build uses Crane to cache external dependencies and the audio crate separately from the picker. Hawk uses its matching Rust driver. Blacksmith builds the app, then downloads that bundle in a separate macOS job for native E2E and the Rune fixture tests. The run provides the app archive, accessibility snapshots and screenshots. Hestia cache GC runs daily and supports a manual dry run.

The manual `tagpr` workflow prepares release pull requests when the release GitHub App is configured. CI builds are available from the private repository's Actions tab.

The README images are captured from Rune's headless fixtures. The live windows use macOS Liquid Glass.

## Private Homebrew releases

The cask downloads a prebuilt app from a `brew-v<version>` tag in this private repository. Publish the app in an isolated Git commit so the binary stays out of the source history. Pin the tag and the artefact commit in the cask.

1. Build the intended source revision with `nix build .#app`.
2. Copy the result to `Device Switcher.app` in a temporary Git repository. Verify the copied bundle with `codesign --verify --strict` and commit it.
3. Push the artefact commit to a new `refs/tags/brew-v<version>` ref in this repository.
4. Set the cask version from `VERSION` and its `revision` to the artefact commit. Verify the installation before publishing the cask update.

