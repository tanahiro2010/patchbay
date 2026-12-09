# Development

Building requires an Apple silicon Mac running macOS 26 or later and Nix. The local app has an ad-hoc signature.

Each ad-hoc rebuild loses its Accessibility grant. Local builds share the release bundle ID, so System Settings may list a stale entry named after a Nix store path. Run `tccutil reset Accessibility com.ryoppippi.patchbay`, then grant access again. The hardware key tap runs only in live mode. E2E and tooling use the fixture picker.

```nu
nix build .#app
^open (realpath result)
```

To skip building, install the signed [nightly prerelease](https://github.com/x-ryoppippi/patchbay/releases/tag/nightly).

Run `direnv allow` once in the repository. direnv then loads the development shell, with the pinned Rust toolchain, rust-analyzer, the formatters and the Git hooks, whenever you enter the directory. Without direnv, run `nix develop` instead. The hooks run formatting and Gitleaks and check Conventional Commit titles. The PR title check uses the same validator.

```nu
just ci-check
just ci-build
```

Hawk uses the matching Rust driver. Blacksmith also runs Hestia cache GC daily with a manual dry-run option.

## What CI runs

Every workflow step that builds, tests or formats calls a `just` recipe, so the same command runs locally from the development shell. A workflow passes only what belongs to its runner, such as `$RUNNER_TEMP` paths and the commit; the rest lives in the justfile. Jobs run recipes with the flake’s pinned `just`, `nix run --inputs-from . nixpkgs#just -- <recipe>`. The recipes use the default shell and invoke executable Nushell scripts. Each script’s Nix shebang supplies its pinned interpreter. From the repository root, run a script directly with `./scripts/nightly.nu --help`, or use `nu scripts/nightly.nu --help` in the development shell.

| Workflow and job | Recipes                                                                                                                                                                          |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| CI `check`       | `just ci-check`: every flake check except the Rust builds                                                                                                                        |
| CI `build`       | `just ci-build` (clippy, tests, Hawk, the stable and nightly app bundles, the picker fixtures), `just bundle-archive <out>`, `just size-measure`, `just size-report <size.json>` |
| CI `e2e-tests`   | `just e2e <Patchbay.app> --record`                                                                                                                                               |
| PR title         | `just pr-title-check <title>`                                                                                                                                                    |
| Nightly          | `just nightly-check <repo> <head>`                                                                                                                                               |
| autofix.ci       | `just formatter`, `just fmt`                                                                                                                                                     |

`ci-check`, `ci-build` and `formatter` build for the current system, `nix eval --impure --raw --expr builtins.currentSystem`; `just system=<system> ci-check` picks another. What stays inline in a workflow is GitHub’s own plumbing: the signing keychain, publishing releases and the comment workflows.

## Branch rules

`main`’s ruleset lives in `.github/rulesets/main.json`, the body GitHub’s [rulesets API](https://docs.github.com/en/rest/repos/rules) takes. It requires the CI `check` and `e2e` jobs and the PR title workflow’s `pr-title` job from GitHub Actions, and nobody can bypass it. Pull requests merge through a merge queue: auto-merge, or **Merge when ready**, adds a pull request once all three pass on it, and the queue squash-merges it only after `check` and `e2e` pass again on the pull request merged onto the latest `main`, together with any queued ahead of it. Every pull request reports each of them: `check` and `pr-title` always run, and `e2e` is skipped when only prose changed, which GitHub counts as passing. In the queue, `pr-title` is skipped, since it judges the pull request rather than the merged code, and `e2e` follows the same path filter over the queued changes. To run every job anyway, add the `ci:full` label and push or use **Re-run all jobs** on the CI run (re-running only failed jobs keeps the old `changes` result); the `changes` job reads the label when it runs. A required check that never reports blocks the merge, so gate a job behind a path filter the way `e2e` is, not with `paths-ignore`.

CI jobs that do any real work (build, test, lint, format, record) run on the largest Blacksmith instance for their OS; jobs that only call the GitHub API, with no Nix and no build, use `ubuntu-slim`. Check https://docs.blacksmith.sh when adding a job or when Blacksmith adds larger runners. On macOS that is `blacksmith-12vcpu-macos-26`, not the same-sized macOS 27 runner, because 27 is slower per core.

## Architecture

| Location          | What belongs here                                                                        | Workspace dependencies |
| ----------------- | ---------------------------------------------------------------------------------------- | ---------------------- |
| `crates/types`    | Data shared across boundaries, including devices, routes, controls, screens and modes    | None                   |
| `crates/callback` | Token registry that keeps native callback contexts alive while deliveries are in flight  | None                   |
| `crates/audio`    | CoreAudio queries, listeners and writes, IOBluetooth and AirPods monitoring              | types, callback        |
| `crates/display`  | CoreGraphics display configuration, lid state and DDC commands                           | types, callback        |
| `crates/core`     | Picker state, priority and input policy, messages, effects and the fixture platform      | types                  |
| `crates/ui`       | Rune views, palette, icons, tray rasterisation, key translation and transaction handling | core, types            |
| `src/`            | App and window setup, instance handling, macOS event taps, workers and `MacPlatform`     | All six libraries      |

To add a picker action, define its `Msg` in core and send it from the Rune handler in ui. The UI builds a `Frame` from the current transaction and calls `Root::dispatch`. The root owns the `Model` and its `Platform`. Core can probe the platform synchronously, for example to read the selected route after a write. It applies platform effects in order and returns UI effects for the same handler to apply to Rune’s `Tx`, including focus, animation and wake deadlines.

Native framework calls use the objc2 framework crates. Pass a native callback a token from `patchbay_callback::register` rather than a raw pointer, and run its body through `dispatch`, so a late delivery finds no context and a panic stays out of the native caller. If `subscribe` fails, it must first undo any native registration it made. Callbacks already in flight when `unregister` runs may still dispatch the token, so keep every step that can panic inside the `dispatch` closure. For a new hardware operation, implement the effect on `MacPlatform` and model the fixture response in `FakePlatform`. Workers queue results through `AppHandle<Root>` as `Msg::Report`. Dispatch tells Rune whether the report needs a view update. Keep platform preferences live where input depends on them. For example, the app supplies the function that reads the current double-click interval for a frame.

`just ci-check` verifies that the normal dependency graphs of types and core exclude Rune, objc2 and the hardware crates. The ui check inspects direct dependencies for objc2, its framework crates, libc, audio, display and callback. Rune brings its own native dependencies.

## Dependency builds

`nix/cargo-vendor.nix` vendors the Cargo dependencies from `Cargo.lock`. crates.io packages come by their lock checksums, so a lock change needs no hash update. Git packages come by a hash per locked rev in that file, so a fully cached build evaluates without cloning them; evaluation fails with how to get the new hash when a locked rev has none. Every Nix build of the workspace uses that one vendor tree.

Flake builds keep compiled dependencies in four outputs, one each for the release binary, Clippy and the tests, Hawk, whose toolchain differs, and the picker's fixture binary, which enables Rune's tooling. A source edit reuses all four; only a manifest or `Cargo.lock` change rebuilds them. Hawk's dependency build runs with a fixed configuration, so editing `hawk.toml` or `scripts/hawk.nu` reuses it too. Every dependency-only output is named with version 0.0.0 rather than `VERSION`, so a release bump reuses them as well; `checks.aarch64-darwin.dependency-cache-keys` fails if one would not. The check builds leave out debug info, which a failing test does not need to report where it panicked.

To profile, build with `cargo build -p patchbay --profile profiling`: the release build's code, with full debug info and its symbols kept, in `target/profiling/patchbay`.

### Rune updates

Rune has no releases, so `Cargo.toml` pins every Rune crate, and every crate Rune's own workspace patches, at one commit of Rune's default branch, `dev`. An update flows through three steps:

1. Renovate proposes the newest `dev` commit once a week (Mondays, 00:00–06:00 UTC) as one pull request that rewrites every rev. A Git commit has no release timestamp, so the three-day release age can't apply; instead the pull request never automerges, and a person merges it.
2. On that pull request, the `autofix.ci` workflow runs `scripts/update-rune.nu`. It relocks Rune's packages in `Cargo.lock`, along with any crate `[patch.crates-io]` takes from Rune that the lock still takes from elsewhere, and recomputes Rune's source hash in `nix/cargo-vendor.nix`, and autofix.ci commits the result. `.cargo/config.toml` holds `cargo update` and `cargo add` to the same three-day release age Renovate waits for (versions already in `Cargo.lock` are exempt); the script lifts that for its relock, so a rev that needs a crate published since still relocks. If a patch still doesn't apply after that, because Patchbay's own requirement rules out the version Rune patches, the script fails rather than leave the crate unpatched. When the lock and the hash already match the pinned rev, the script changes nothing and reaches no network, so the workflow runs it on every pull request.
3. CI builds and tests the result like any other change.

Before merging, read Rune's changelog (`changelog/unreleased/` in its repository) between the two revs. Renovate can't add a crate Rune's workspace newly patches. To bump Rune by hand, change every rev that points at Rune and run the script with the flake's Rust toolchain:

```sh
nix shell .#rust-toolchain --command ./scripts/update-rune.nu
```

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

### Documentation images

The images in `docs/images` are rendered, never taken by hand. `scripts/docs-images.toml` lists each one; `just docs-images` renders every one in light and dark to `docs/images/<name>-<theme>.png` at 2×, compresses them losslessly with oxipng and deletes the images the list no longer has. `--only <text>` renders just the images whose name contains it. Pass `target/debug/patchbay` to use an existing debug build. Re-run it after a change to anything an image shows, and commit the result. Rune's headless renderer paints a composited frost colour. macOS draws the live Liquid Glass blur, wallpaper refraction and window shadow when the app runs.

A page embeds an image as a `<picture>` whose `prefers-color-scheme: dark` source is the dark image, so GitHub shows the one matching the reader's theme:

```html
<picture>
	<source media="(prefers-color-scheme: dark)" srcset="images/picker-dark.png" />
	<img src="images/picker-light.png" alt="What the image shows" width="360" />
</picture>
```

Pixels differ from Mac to Mac (fonts and the GPU), so CI doesn't render the images again. `checks.docs-images` runs the `check` subcommand of `scripts/docs-images.nu` instead: every listed image exists in both themes, `docs/images` holds nothing else, a page or the README embeds each one and every image either embeds exists.

### Native E2E

Native E2E drives the packaged nightly bundle with `agent-desktop` and `--e2e-window`. `run-suite` in `scripts/e2e/driver.nu` prints agent-desktop's version and status, checks the Accessibility and Screen Recording grants, starts the bundle's executable directly and keeps its output in `target/e2e/patchbay.log`, then stops it when the scenarios finish. This mode opens one fixture picker with no menu bar item or hardware watchers. Grant Accessibility and Screen Recording access on the test Mac. Close any running Patchbay copy before running the native test.

```nu
nix shell --inputs-from . llm-agents#agent-desktop nixpkgs#ffmpeg nixpkgs#coreutils --command just e2e result --record
```

Add native scenarios in `scripts/e2e` and call them from `scripts/e2e.nu`. Match accessible properties for assertions and use a clickable reference only when sending an action.

`--record` captures the first 75 seconds of the real interaction with the runner's existing Screen Recording grant; it does not request or change permissions. It waits for the FFmpeg AVFoundation capture to encode its first frame before driving the picker, captures the screen without audio, and checks that the H.264 MP4 has at least 600 frames, lasts at least 40 seconds and covers the whole scenario before attaching it as `picker-flow.mp4`. `recording/metadata.json` keeps what ffprobe reported. A process deadline bounds capture failures; logs and rejected footage remain in the full artefact, including after a scenario failure. Local runs record only when explicitly given `--record`; use a disposable machine.

The audio fixture uses F8 to deliver a simulated external default-route change and F9 to toggle the lid state. F10 toggles a simulated Command press, and F1 simulates a click on the menu bar icon, which closes the open panel. The native E2E runs the tray scenario last because a hidden panel no longer receives keys to open it again. F1 is used because agent-desktop sends only F1 to F12 and F11 is reserved for Show Desktop. The headless shortcut fixture checks the reveal delay and release with both Rune modifier events and the simulated keys.

F3 and F4 simulate brightness down and up. F5 and F6 simulate volume down and up. F7 simulates mute. The **Allow in System Settings** button simulates the Accessibility grant in the fixture picker.

Fixture resolution changes go through the picker UI, so they need no function key. Offscreen checks, native E2E and documentation screenshots use the same fixture modes.

### Native E2E evidence

CI collects screenshots and any MP4, MOV or WebM recordings in `e2e-media`, with logs and detailed replies in `e2e`. The E2E comment workflow (`e2e-comment.yml`) uses the same body for pull request comments and commit comments: images render inline and recordings use GitHub's video player.

Automatic attachment uploads need the optional repository secret `E2E_ASSET_TOKEN`, containing an accepted GitHub OAuth or personal access token with write access to the repository. The ordinary `GITHUB_TOKEN` can post the comment but cannot upload user attachments. Without it, or if the upload fails, the comment keeps the media download and logs. Inline uploads are limited to runs whose source repository is this repository; fork pull requests keep the download link rather than publishing contributor-controlled files under the upload account.

The privileged reporting job checks out only the default branch and never runs pull request code. Its uploader, `scripts/e2e-assets.nu`, accepts top-level regular media files with safe names and matching signatures, up to 50 files, 10 MB per image or 100 MB per video. Uploaded URLs must belong to GitHub's attachment service. Optional setup, download and upload operations have bounded timeouts so they leave time to post the result and fallback links. The raw upload protocol follows GitHub CLI 2.104.0 and is not a documented REST contract, so compatibility failures use the same fallback.

For local inspection, the uploader defaults to a JSON manifest without network access. Explicit upload reads `GH_TOKEN` from the caller's environment:

```sh
./scripts/e2e-assets.nu x-ryoppippi/patchbay target/e2e
./scripts/e2e-assets.nu x-ryoppippi/patchbay target/e2e --upload
```

### Display hardware checks

Run these checks with the owner present and restore their starting resolution afterwards.

- On a Dell U5226KW, switch from Default to Native (1×) and back. Check that Default returns to 120 Hz and 10-bit colour, and that DDC brightness still works.
- On the MacBook display, pick another scaled size and switch back. Compare the offered sizes with System Settings and check the refresh readout for ProMotion.
- Try changing resolution with an app in full screen on the target display. If macOS reports that the display is busy, verify that the picker shows the warning and retains the previous mode.
- Set up mirroring and verify that only the primary display offers resolution switching. Close the lid with an external display connected and confirm that the inactive MacBook display disappears.
- Change the menu-bar display’s scale and check whether the panel dismisses or remains anchored to the menu bar item. Check that the new mode is reported immediately and survives a logout.
- Check the list with a BetterDisplay virtual display present.

Run `just social-preview` to render `packaging/social-preview.svg` with the dark overview screenshot to `packaging/social-preview.png`, then upload it under the repository’s **Settings → General → Social preview**.

## App size

CI's `build` job measures the `nix build .#app` bundle it already builds, the release profile (fat LTO, one codegen unit, stripped) that `scripts/package-app.nu` signs and ships, so no second build is made. `scripts/size.nu measure` records the bytes of `Contents/MacOS/patchbay`, of the whole `Patchbay.app`, of a zip made the way the release's ZIP is (`ditto -c -k --sequesterRsrc --keepParent` on a copy named `Patchbay.app`), of the `m1ddc` helper, and of the Resources: `Third-Party-Notices.txt`, the icons and everything else. CI uploads the figures from every build, on `main` and on pull requests, as the `size` artefact.

On a pull request, `scripts/size.nu report` compares them with those of the CI run on the `main` commit the pull request's merge commit sits on, its merge base with `main`, or, when that run measured nothing (it was cancelled, or hasn't finished), with the latest `main` run that did, and says which (`scripts/main-build.nu`). The comparison goes to the job's summary, and the Size comment workflow (`size-comment.yml`) keeps one comment on the pull request up to date with it. Growth over 1% or 100 KiB is marked, but size is informational: nothing fails on it. The comment workflow runs on `workflow_run`, so it has a token that can comment even on a pull request from a fork; it runs only the default branch's code, and `report` reads the pull request's figures as data, refusing any that aren't whole byte counts under the names it knows. `main`'s figures are only recorded.

```sh
nix build .#app
./scripts/size.nu measure result --out target/size.json
./scripts/size.nu report target/size.json                              # the sizes alone
./scripts/size.nu report target/size.json --repo x-ryoppippi/patchbay  # against main's (needs gh)
```

## Verifying before a pull request

Attach screenshots to a pull request that changes what the app shows. CI's native E2E records the picker for every pull request that changes the app. To see a change running on a real Mac, run it on a [Testbox](#remote-development-with-testbox) with the [verify-on-testbox skill](../.agents/skills/verify-on-testbox/SKILL.md); a recording is optional.

E2E is the evidence that counts. Extend it first, and add a unit test only for what E2E can't reach or pin down, never to repeat what it already shows.

## Remote development with Testbox

The development shell includes Blacksmith CLI 0.7.54. The manually dispatched `testbox-dev.yml` workflow compiles native test dependencies (`just warm-tests`) on a disposable Apple silicon runner, then keeps it available for commands. It uses the same macOS runner and Nix setup as CI. CI jobs that do any real work run on the largest Blacksmith instance for their OS.

After this workflow is available on the repository's default branch, start a box from the root of the worktree you want to test:

```sh
blacksmith auth status
blacksmith --org x-ryoppippi testbox warmup .github/workflows/testbox-dev.yml \
  --ref <pushed-branch> --job dev --idle-timeout 15
tmux='~/.nix-profile/bin/tmux -S /tmp/testbox.sock run-shell -c $PWD'
blacksmith --org x-ryoppippi testbox run --id <id> \
  "$tmux 'nix develop --command cargo clippy --workspace --all-targets -- -D warnings'"
blacksmith --org x-ryoppippi testbox run --id <id> \
  "$tmux 'nix develop --command cargo test --workspace'"
blacksmith --org x-ryoppippi testbox stop --id <id>
```

Commands arrive over SSH without Nix on `PATH` or the screen recording grant the runner image gives the job. `run-shell` runs them in a tmux server the job started, with the job's environment and grants, and returns their exit status.

The CLI finds the repository from `origin`, which must name `x-ryoppippi/patchbay`. Each agent or worktree gets its own box and ID. Run commands from the worktree root: the CLI mirrors that directory with `rsync --delete`, including tracked and untracked files that Git does not ignore. Ignored build directories stay on the runner. Check which files will be exported before the first run; a Git-ignored file is not evidence that every other local file is safe to send.

Use Cargo directly for iteration. Synced new files are present on disk but are not added to the remote Git index, so a Git flake build can omit them. Cargo reads them directly and reuses the box's ignored `target/` between runs. Push new Nix inputs before warming a ref that needs them.

The box holds its own configuration and build outputs. Run `nix run --inputs-from . nixpkgs#just -- e2e result --record` through `run-shell`. The workflow installs agent-desktop and ffmpeg, and the recipe checks the grants first and stops if one is missing.

Stop a box when finished; the idle timeout is a fallback and the workflow has a four-hour limit.

## Packaging and licences

`just bundle-archive` copies the Nix app into a portable tarball. `just package` produces a local ad-hoc-signed ZIP and DMG under `dist`. See [Releasing](releasing.md) for the signed nightly and stable workflows.

The Nix bundle carries the third-party notices and m1ddc licence in `Contents/Resources`. `deny.toml` governs Cargo licences and `packaging/third-party.toml` records copyright notices for vendored code and assets.

## Formatting

`nix fmt` runs treefmt with nixfmt, deadnix and statix for Nix, rustfmt, oxfmt (configured in `.oxfmtrc.json`) for JSON, YAML, TOML and Markdown, nufmt for Nushell, typos (`typos.toml`; it only reports, since a typo's fix needs a person), the [comment lint](#comments) and actionlint and zizmor for the workflows. `nix flake check` fails on anything left unformatted.

Entering the development shell sets up Git hooks (`nix/repo-hooks.nix`, run by [hk](https://hk.jdx.dev)): treefmt and `gitleaks protect` on each commit, the Conventional Commit title check on each commit message, and `treefmt --fail-on-change` and `gitleaks detect` on each push. What treefmt fixes on commit goes into that commit. The hooks are config-based hooks, which need Git 2.54 or later; older Git skips them without a warning. Every worktree of the clone runs the hooks of the branch it has checked out, and refuses commits until its development shell has started once. Never skip them with `HK=0` or `--no-verify`; if a commit reports that the worktree has no hooks set up, enter its development shell.

On every pull request, the `autofix.ci` workflow runs `nix fmt`, and autofix.ci commits the fixes, so unformatted files come back formatted instead of failing CI. autofix.ci accepts fixes only from a workflow with that exact name. The flake targets only aarch64-darwin, but it exports the same treefmt configuration as `formatter.x86_64-linux`, so the workflow runs on a cheap Linux runner. The `treefmt` check in CI still fails where autofix.ci can't commit, such as a pull request from a fork that hasn't installed the app, and on what the formatters report but can't fix, such as a typo, a [comment](#comments), an actionlint error or a zizmor finding. The workflow also runs on every push to `main`, without formatting or committing anything, because Blacksmith saves the job's Nix store only from `main`; without it, every pull request would download the formatter, Nushell and cargo again.

## Comments

Code has no comments: they go stale, and they excuse code that should be fixed. Say it in names, types and tests, or in the commit message; what a reader needs across changes goes in `docs/`. treefmt fails on one, doc comments included, with [ast-grep](https://ast-grep.github.io) and the rules in `nix/comment-lint.nix`. It cannot be suppressed and only reports, so a comment's content is moved or dropped by a person. Shell inside another language's string, such as a workflow's `run` or a `just` recipe's body, is not checked.

It allows only what a program or a licence needs: `// SAFETY:` and `/// # Safety`, copyright and SPDX notices, shebangs, `zizmor: ignore` directives, an action's version beside its pinned SHA, the help text of a Nushell `main` and of a `just` recipe, and `spellchecker:` markers.
