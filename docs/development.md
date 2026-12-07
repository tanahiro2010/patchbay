# Development

Building requires an Apple silicon Mac running macOS 26 or later and Nix. The local app has an ad-hoc signature.

Each ad-hoc rebuild loses its Accessibility grant. Local builds share the release bundle ID, so System Settings may list a stale entry named after a Nix store path. Run `tccutil reset Accessibility com.ryoppippi.patchbay`, then grant access again. The hardware key tap runs only in live mode. E2E and tooling use the fixture picker.

```nu
nix build .#app
^open (realpath result)
```

To skip building, download the unsigned **Patchbay-macos-arm64** artefact from a successful main-branch [CI run](https://github.com/x-ryoppippi/patchbay/actions/workflows/ci.yml). Like a local build, it needs Accessibility access granted again after each update.

Run `direnv allow` once in the repository. direnv then loads the development shell, with the pinned Rust toolchain and the Git hooks, whenever you enter the directory. Without direnv, run `nix develop` instead. The hooks run formatting and Gitleaks and check Conventional Commit titles. The PR title check uses the same validator.

```nu
just ci-check
just ci-build
```

Hawk uses the matching Rust driver. Blacksmith also runs Hestia cache GC daily with a manual dry-run option.

CI runs recipes with the flake’s pinned `just`, for example `nix run --inputs-from . nixpkgs#just -- ci-check`. The recipes use the default shell and invoke executable Nushell scripts. Each script’s Nix shebang supplies its pinned interpreter. From the repository root, run a script directly with `./scripts/nightly.nu --help`, or use `nu scripts/nightly.nu --help` in the development shell.

## Architecture

| Location | What belongs here | Workspace dependencies |
| --- | --- | --- |
| `crates/types` | Data shared across boundaries, including devices, routes, controls, screens and modes | None |
| `crates/callback` | Token registry that keeps native callback contexts alive while deliveries are in flight | None |
| `crates/audio` | CoreAudio queries, listeners and writes, IOBluetooth and AirPods monitoring | types, callback |
| `crates/display` | CoreGraphics display configuration, lid state and DDC commands | types, callback |
| `crates/core` | Picker state, priority and input policy, messages, effects and the fixture platform | types |
| `crates/ui` | Rune views, palette, icons, tray rasterisation, key translation and transaction handling | core, types |
| `src/` | App and window setup, instance handling, macOS event taps, workers and `MacPlatform` | All six libraries |

To add a picker action, define its `Msg` in core and send it from the Rune handler in ui. The UI builds a `Frame` from the current transaction and calls `Root::dispatch`. The root owns the `Model` and its `Platform`. Core can probe the platform synchronously, for example to read the selected route after a write. It applies platform effects in order and returns UI effects for the same handler to apply to Rune’s `Tx`, including focus, animation and wake deadlines.

Native framework calls use the objc2 framework crates. Pass a native callback a token from `patchbay_callback::register` rather than a raw pointer, and run its body through `dispatch`, so a late delivery finds no context and a panic stays out of the native caller. If `subscribe` fails, it must first undo any native registration it made. Callbacks already in flight when `unregister` runs may still dispatch the token, so keep every step that can panic inside the `dispatch` closure. For a new hardware operation, implement the effect on `MacPlatform` and model the fixture response in `FakePlatform`. Workers queue results through `AppHandle<Root>` as `Msg::Report`. Dispatch tells Rune whether the report needs a view update. Keep platform preferences live where input depends on them. For example, the app supplies the function that reads the current double-click interval for a frame.

`just ci-check` verifies that the normal dependency graphs of types and core exclude Rune, objc2 and the hardware crates. The ui check inspects direct dependencies for objc2, its framework crates, libc, audio, display and callback. Rune brings its own native dependencies. The portability check compiles types, core and their tests for Linux.

Crane builds external dependencies, then hardware (types, callback, audio and display), core, ui and the app. A view edit reuses the hardware and core artefacts. Clippy and test caches also end at core. The release app still links with fat LTO. The `dependency-cache-keys` check exercises these rebuild boundaries.

## Launching a second copy

A normal launch from Finder, a nightly or stable bundle, or `cargo run` shares one menu bar item per user. A second process sends an open-picker request to the first and exits. The socket lives under the bundle ID in macOS’s per-user runtime directory, so the executable path, home directory length and shell’s temporary directory do not affect handover.

A directory lock lets one process at a time create or recover the socket. macOS releases the lock when setup finishes and closes the socket when the owner exits, even after a crash. The next launch can then replace the stale socket. Builds with another bundle ID never hand over.

## Menu bar icon

The tray draws the picker’s vector glyphs from `crates/ui/src/icons.rs` with `rune::text::icon_coverage`. Add new kinds in `DeviceKind::of` and map them in `kind_glyph`. The picker uses its current output snapshot to update the icon when the kind changes and the tooltip when the name changes. Rune sets the VoiceOver label when it creates the tray. Updating it with the output name needs support in Rune.

Fixture, tooling and native E2E modes run without a tray. Unit tests cover the icon choice and template pixels, and the settings fixture exercises the radio buttons.

## Picker tests

The Rune fixture suite checks layout, drag and keyboard ordering, visibility, volume, brightness, display resolution, Bluetooth and the activity popup.

```nu
nix build --no-link .#checks.aarch64-darwin.picker
```

This check builds a separate executable with Rune's offscreen tooling enabled. For iteration from the development shell, run `nu scripts/check-picker.nu` against the debug build. With tooling enabled, `--fixture-audio` writes the picker tree to standard output. Use `--window picker --tree FILE` to save it. The packaged release reports a tooling error for offscreen commands.

Run `just docs-images` to regenerate the 2× light and dark screenshots from the fixture manifest. Pass `target/debug/patchbay` to use an existing debug build. Rune's headless renderer paints a composited frost colour. macOS draws the live Liquid Glass blur, wallpaper refraction and window shadow when the app runs.

Native E2E drives the packaged nightly bundle with `agent-desktop` and `--e2e-window`. This mode opens one fixture picker with no menu bar item or hardware watchers and stays open until the driver closes it. Grant Accessibility and Screen Recording access on the test Mac. Close any running Patchbay copy before running the native test. CI uses a separate Blacksmith job and links the screenshots, recording and accessibility logs from the pull request.

```nu
nix shell --inputs-from . llm-agents#agent-desktop nixpkgs#ffmpeg nixpkgs#coreutils --command just e2e result --record
```

Add native scenarios in `scripts/e2e` and call them from `scripts/e2e.nu`. Match accessible properties for assertions and use a clickable reference only when sending an action.

The audio fixture uses F8 to deliver a simulated external default-route change and F9 to toggle the lid state. F10 toggles a simulated Command press, because agent-desktop sends only F1 to F12 and F11 is reserved for Show Desktop. The headless shortcut fixture checks the reveal delay and release with both Rune modifier events and the simulated keys.

F3 and F4 simulate brightness down and up. F5 and F6 simulate volume down and up. F7 simulates mute. The **Allow in System Settings** button simulates the Accessibility grant in the fixture picker.

Fixture resolution changes go through the picker UI, so they need no function key. Offscreen checks, native E2E and documentation screenshots use the same fixture modes.

### Display hardware checks

Run these checks with the owner present and restore their starting resolution afterwards.

- On a Dell U5226KW, switch from Default to Native (1×) and back. Check that Default returns to 120 Hz and 10-bit colour, and that DDC brightness still works.
- On the MacBook display, pick another scaled size and switch back. Compare the offered sizes with System Settings and check the refresh readout for ProMotion.
- Try changing resolution with an app in full screen on the target display. If macOS reports that the display is busy, verify that the picker shows the warning and retains the previous mode.
- Set up mirroring and verify that only the primary display offers resolution switching. Close the lid with an external display connected and confirm that the inactive MacBook display disappears.
- Change the menu-bar display’s scale and check whether the panel dismisses or remains anchored to the menu bar item. Check that the new mode is reported immediately and survives a logout.
- Check the list with a BetterDisplay virtual display present.

Run `just social-preview` to render `packaging/social-preview.svg` with the dark overview screenshot to `packaging/social-preview.png`, then upload it under the repository’s **Settings → General → Social preview**.

## Packaging and licences

`just bundle-archive` copies the Nix app into a portable tarball. `just package-release nightly` produces a local ZIP and DMG. See [Releasing](releasing.md) for the signed nightly and stable workflows.

The Nix bundle carries the third-party notices and m1ddc licence in `Contents/Resources`. `deny.toml` governs Cargo licences and `packaging/third-party.toml` records copyright notices for vendored code and assets.

## Formatting

On every pull request, the `autofix.ci` workflow runs `nix fmt`, and autofix.ci commits the fixes, so unformatted files come back formatted instead of failing CI. autofix.ci accepts fixes only from a workflow with that exact name. The flake, and with it the treefmt formatter, targets only aarch64-darwin, so the workflow runs on a macOS runner. `just ci-check` still fails on what the formatters report but can't fix, such as a [comment](#comments). The workflow also runs on every push to `main`, without formatting or committing anything, because Blacksmith saves the job's Nix store only from `main`; without it, every pull request would start from a cold store.

## Comments

Code has no comments: they go stale, and they excuse code that should be fixed. Say it in names, types and tests, or in the commit message; what a reader needs across changes goes in `docs/`. treefmt fails on one, doc comments included, with [ast-grep](https://ast-grep.github.io) and the rules in `nix/comment-lint.nix`. It cannot be suppressed and only reports, so a comment's content is moved or dropped by a person. Shell inside another language's string, such as a workflow's `run` or a `just` recipe's body, is not checked.

It allows only what a program or a licence needs: `// SAFETY:` and `/// # Safety`, copyright and SPDX notices, shebangs, `zizmor: ignore` directives, an action's version beside its pinned SHA, and the help text of a Nushell `main` and of a `just` recipe.
