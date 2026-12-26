# Development

Building requires an Apple silicon Mac running macOS 26 or later with Xcode and Nix. The local app has an ad-hoc signature.

Each ad-hoc rebuild loses its Accessibility grant. Local builds share the release bundle ID, so System Settings may list a stale entry named after a Nix store path. Run `tccutil reset Accessibility com.ryoppippi.patchbay`, then grant access again. The hardware key tap runs only in live mode. E2E and tooling use the fixture picker.

```nu
just build
./result/Contents/MacOS/patchbay
```

To skip building, install the signed [nightly prerelease](https://github.com/x-ryoppippi/patchbay/releases/tag/nightly).

Run `direnv allow` once in the repository. direnv then loads the development shell, with the formatters and the Git hooks, whenever you enter the directory. Without direnv, run `nix develop` instead. The hooks run formatting and Gitleaks and check Conventional Commit titles. The PR title check uses the same validator.

```nu
just ci-check
just ci-build
```

Blacksmith also runs Hestia cache GC daily with a manual dry-run option.

## What CI runs

Every workflow step that builds, tests or formats calls a `just` recipe, so the same command runs locally from the development shell. A workflow passes only what belongs to its runner, such as `$RUNNER_TEMP` paths and the commit; the rest lives in the justfile. Jobs run recipes with the flake’s pinned `just`, `nix run --inputs-from . nixpkgs#just -- <recipe>`. The recipes use the default shell and invoke executable Nushell scripts. Each script’s Nix shebang supplies its pinned interpreter. From the repository root, run a script directly with `./scripts/nightly.nu --help`, or use `nu scripts/nightly.nu --help` in the development shell.

| Workflow and job | Recipes                                                                                                                                               |
| ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| CI `check`       | `just ci-check`: the quick flake checks                                                                                                               |
| CI `build`       | `just ci-build` (Swift tests, the app bundle and fixture rendering), `just bundle-archive <out>`, `just size-measure`, `just size-report <size.json>` |
| CI `e2e-tests`   | `just e2e <Patchbay.app> --record`                                                                                                                    |
| PR title         | `just pr-title-check <title>`                                                                                                                         |
| Nightly          | `just nightly-check <repo> <head>`                                                                                                                    |
| autofix.ci       | `just formatter`, `just fmt`                                                                                                                          |

`ci-check`, `ci-build` and `formatter` build for the current system, `nix eval --impure --raw --expr builtins.currentSystem`; `just system=<system> ci-check` picks another. What stays inline in a workflow is GitHub’s own plumbing: the signing keychain, publishing releases and the comment workflows.

## Branch rules

`main`’s ruleset lives in `.github/rulesets/main.json`, the body GitHub’s [rulesets API](https://docs.github.com/en/rest/repos/rules) takes. It requires the CI `check` and `e2e` jobs and the PR title workflow’s `pr-title` job from GitHub Actions, and nobody can bypass it. Pull requests merge through a merge queue: auto-merge, or **Merge when ready**, adds a pull request once all three pass on it, and the queue squash-merges it only after `check` and `e2e` pass again on the pull request merged onto the latest `main`, together with any queued ahead of it. Every pull request reports each of them: `check` and `pr-title` always run, and `e2e` is skipped when only prose changed, which GitHub counts as passing. In the queue, `pr-title` is skipped, since it judges the pull request rather than the merged code, and `e2e` follows the same path filter over the queued changes. To run every job anyway, add the `ci:full` label and push or use **Re-run all jobs** on the CI run (re-running only failed jobs keeps the old `changes` result); the `changes` job reads the label when it runs. A required check that never reports blocks the merge, so gate a job behind a path filter the way `e2e` is, not with `paths-ignore`.

## Architecture

`Package.swift` defines three production targets. PatchbayCore owns the picker model, device priorities and fixture data. PatchbayHardware adapts macOS APIs to the core model. PatchbayApp owns the AppKit views and connects both targets. Keep framework and device access out of the core so its tests can use deterministic fixtures.

## Launching a second copy

A normal launch checks for a running instance using a Unix socket under the bundle ID in the temporary directory. A second copy that connects asks the first to open its picker and exits.

## Menu bar icon

`TrayController` creates the AppKit status item and updates its glyph and tooltip. The fixture renderer exits before the app acquires its single-instance socket or creates the tray.

## Picker tests

Run `./scripts/swift.nu test --filter PickerModelTests` for the picker state machine. Use `PickerModel.preview()` and its scene variants to exercise behaviour without querying or changing live devices.

### Documentation images

Run `just docs-images` to build the Swift executable and render the light and dark fixtures listed in `scripts/docs-images.toml`. The app writes its scenes to a temporary directory with `--render`. Nushell selects the requested files and compresses them with oxipng. Use `just docs-images .build/release/patchbay --only overview --out target/preview` to check an existing binary without changing the documentation.

A page embeds an image as a `<picture>` whose `prefers-color-scheme: dark` source is the dark image, so GitHub shows the one matching the reader's theme:

```html
<picture>
	<source media="(prefers-color-scheme: dark)" srcset="images/picker-dark.png" />
	<img src="images/picker-light.png" alt="What the image shows" width="360" />
</picture>
```

CI renders into a separate directory and checks the committed files independently with `scripts/docs-images.nu check`. The check verifies that every listed image exists in both themes, `docs/images` holds nothing else, each image is embedded in a page or the README and all embedded images exist.

### Native E2E

Native E2E drives the packaged nightly bundle with `agent-desktop` and `--e2e-window`. `run-suite` in `scripts/e2e/driver.nu` prints agent-desktop's version and status, checks the Accessibility and Screen Recording grants, starts the bundle's executable directly and keeps its output in `target/e2e/patchbay.log`, then stops it when the scenarios finish. This mode opens one fixture picker with no menu bar item or hardware watchers. Grant Accessibility and Screen Recording access on the test Mac. Close any running Patchbay copy before running the native test.

```nu
nix shell --inputs-from . llm-agents#agent-desktop nixpkgs#ffmpeg nixpkgs#coreutils --command just e2e result --record
```

Add native scenarios in `scripts/e2e` and call them from `scripts/e2e.nu`. Match accessible properties for assertions and use a clickable reference only when sending an action.

`--record` captures the first 75 seconds of the real interaction with the runner's existing Screen Recording grant; it does not request or change permissions. It waits for the FFmpeg AVFoundation capture to encode its first frame before driving the picker, captures the screen without audio, and checks that the H.264 MP4 has at least 600 frames, lasts at least 40 seconds and covers the whole scenario before attaching it as `picker-flow.mp4`. `recording/metadata.json` keeps what ffprobe reported. A process deadline bounds capture failures; logs and rejected footage remain in the full artefact, including after a scenario failure. Local runs record only when explicitly given `--record`; use a disposable machine.

The audio fixture uses F8 to deliver a simulated external default-route change and F9 to toggle the lid state. F10 toggles a simulated Command press, because agent-desktop sends only F1 to F12 and F11 is reserved for Show Desktop. The headless shortcut fixture checks the reveal delay and release with both Rune modifier events and the simulated keys.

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

CI measures the stripped Swift release bundle before Developer ID signing and notarisation. `scripts/size.nu measure` records the bytes of `Contents/MacOS/patchbay`, of the whole `Patchbay.app`, of a zip made the way the release's ZIP is (`ditto -c -k --keepParent` on a copy named `Patchbay.app`), of the `m1ddc` helper, and of the Resources: `Third-Party-Notices.txt`, the icons and everything else. CI uploads the figures from every build, on `main` and on pull requests, as the `size` artefact.

On a pull request, `scripts/size.nu report` compares them with those of the CI run on the `main` commit the pull request's merge commit sits on, its merge base with `main`, or, when that run measured nothing (it was cancelled, or hasn't finished), with the latest `main` run that did, and says which (`scripts/main-build.nu`). The comparison goes to the job's summary, and the Size comment workflow (`size-comment.yml`) keeps one comment on the pull request up to date with it. Growth over 1% or 100 KiB is marked, but size is informational: nothing fails on it. The comment workflow runs on `workflow_run`, so it has a token that can comment even on a pull request from a fork; it runs only the default branch's code, and `report` reads the pull request's figures as data, refusing any that aren't whole byte counts under the names it knows. `main`'s figures are only recorded.

```sh
just build
./scripts/size.nu measure result --out target/size.json
./scripts/size.nu report target/size.json                              # the sizes alone
./scripts/size.nu report target/size.json --repo x-ryoppippi/patchbay  # against main's (needs gh)
```

## Verifying before a pull request

Attach screenshots to a pull request that changes what the app shows. CI's native E2E records the picker for every pull request that changes the app. To see a change running on a real Mac, run it on a [Testbox](#remote-development-with-testbox) with the [verify-on-testbox skill](../.agents/skills/verify-on-testbox/SKILL.md); a recording is optional.

E2E is the evidence that counts. Extend it first, and add a unit test only for what E2E can't reach or pin down, never to repeat what it already shows.

## Remote development with Testbox

The development shell includes Blacksmith CLI 0.7.54. The manually dispatched `testbox-dev.yml` workflow compiles native test dependencies (`just warm-tests`) on a disposable Apple silicon runner, then keeps it available for commands.

After this workflow is available on the repository's default branch, start a box from the root of the worktree you want to test:

```sh
blacksmith auth status
blacksmith --org x-ryoppippi testbox warmup .github/workflows/testbox-dev.yml \
  --ref <pushed-branch> --job dev --idle-timeout 15
tmux='~/.nix-profile/bin/tmux -S /tmp/testbox.sock run-shell -c $PWD'
blacksmith --org x-ryoppippi testbox run --id <id> \
  "$tmux 'nix develop --command just build'"
blacksmith --org x-ryoppippi testbox run --id <id> \
  "$tmux 'nix develop --command ./scripts/swift.nu test'"
blacksmith --org x-ryoppippi testbox stop --id <id>
```

Commands arrive over SSH without Nix on `PATH` or the screen recording grant the runner image gives the job. `run-shell` runs them in a tmux server the job started, with the job's environment and grants, and returns their exit status.

The CLI finds the repository from `origin`, which must name `x-ryoppippi/patchbay`. Each agent or worktree gets its own box and ID. Run commands from the worktree root: the CLI mirrors that directory with `rsync --delete`, including tracked and untracked files that Git does not ignore. Ignored build directories stay on the runner. Check which files will be exported before the first run; a Git-ignored file is not evidence that every other local file is safe to send.

Use `./scripts/swift.nu` for iteration. SwiftPM reuses `.build/` between runs. Stage new Nix inputs explicitly before building from a flake.

The box holds its own configuration and build outputs. Run `nix run --inputs-from . nixpkgs#just -- e2e result --record` through `run-shell`. The workflow installs agent-desktop and ffmpeg, and the recipe checks the grants first and stops if one is missing.

Stop a box when finished; the idle timeout is a fallback and the workflow has a four-hour limit.

## Packaging and licences

`just bundle-archive` copies the Swift app into a portable tarball. `just package` produces a local ad-hoc-signed ZIP and DMG under `dist`. See [Releasing](releasing.md) for the signed nightly and stable workflows.

The `bundle-inputs` Nix package supplies m1ddc, its licence and both icons. The build checks the executable and helper for Nix store linkage before signing the bundle.

## Formatting

`nix fmt` runs treefmt with nixfmt, deadnix and statix for Nix, oxfmt (configured in `.oxfmtrc.json`) for JSON, YAML, TOML and Markdown, nufmt for Nushell, typos (`typos.toml`; it only reports, since a typo's fix needs a person), the [comment lint](#comments) and actionlint and zizmor for the workflows. `nix flake check` fails on anything left unformatted.

Entering the development shell sets up Git hooks (`nix/repo-hooks.nix`, run by [hk](https://hk.jdx.dev)): treefmt and `gitleaks protect` on each commit, the Conventional Commit title check on each commit message, and `treefmt --fail-on-change` and `gitleaks detect` on each push. What treefmt fixes on commit goes into that commit. The hooks are config-based hooks, which need Git 2.54 or later; older Git skips them without a warning. Every worktree of the clone runs the hooks of the branch it has checked out, and refuses commits until its development shell has started once. Never skip them with `HK=0` or `--no-verify`; if a commit reports that the worktree has no hooks set up, enter its development shell.

On every pull request, the `autofix.ci` workflow runs `nix fmt`, and autofix.ci commits the fixes, so unformatted files come back formatted instead of failing CI. autofix.ci accepts fixes only from a workflow with that exact name. The flake targets only aarch64-darwin, but it exports the same treefmt configuration as `formatter.x86_64-linux`, so the workflow runs on a cheap Linux runner. The `treefmt` check in CI still fails where autofix.ci can't commit, such as a pull request from a fork that hasn't installed the app, and on what the formatters report but can't fix, such as a typo, a [comment](#comments), an actionlint error or a zizmor finding. The workflow also runs on every push to `main`, without formatting or committing anything, because Blacksmith saves the job's Nix store only from `main`; without it, every pull request would download the formatter and Nushell again.

## Comments

Code has no comments: they go stale, and they excuse code that should be fixed. Say it in names, types and tests, or in the commit message; what a reader needs across changes goes in `docs/`. treefmt fails on one, doc comments included, with [ast-grep](https://ast-grep.github.io) and the rules in `nix/comment-lint.nix`. It cannot be suppressed and only reports, so a comment's content is moved or dropped by a person. Shell inside another language's string, such as a workflow's `run` or a `just` recipe's body, is not checked.

It allows only what a program or a licence needs: `// SAFETY:` and `/// # Safety`, copyright and SPDX notices, shebangs, `zizmor: ignore` directives, an action's version beside its pinned SHA, the help text of a Nushell `main` and of a `just` recipe, and `spellchecker:` markers.
