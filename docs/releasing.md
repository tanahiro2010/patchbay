# Releasing

Patchbay publishes signed and notarised macOS builds on the stable and nightly channels.

## Nightly channel

**Nightly** builds `main`, moves the `nightly` tag to it and replaces the files on the `nightly` prerelease, every six hours and on demand. A scheduled run first runs `just nightly-check` (`scripts/nightly.nu`), which reads the commit the published nightly was built from out of the `+<commit>` suffix of the `version` in its `update.json`, the feed installed nightly copies check for updates. When `main` is that commit, matched by prefix since the suffix is abbreviated, the run skips packaging and ends green with a notice that the nightly is already up to date. When there is no nightly yet it builds; when `update.json` is missing or names no commit it builds and warns. A run started by hand always builds. To publish one as soon as a pull request merges, a maintainer adds the `nightly` label to it, before or after the merge; `.github/workflows/nightly-on-merge.yml` then starts Nightly on `main`. The packaging job signs and notarises a ZIP and a DMG and publishes them as a prerelease. Settings shows **Nightly** and the short commit.

## Stable channel

tagpr uses the release GitHub App to open a release PR against main with the next `VERSION`. Once CI passes and the owner merges the PR, tagpr creates the corresponding `v` tag. The workflow packages the stable app, creates its release with changelogithub's notes and uploads the signed assets to it. Settings shows the version from `VERSION`.

## Signed builds

The Nix package (`nix build .#app`) is the same for both channels: its `Info.plist` carries `VERSION`, and it ships both the stable and the nightly icon. `scripts/package-app.nu` copies it out of the store and stamps the channel into `Info.plist`: `CFBundleShortVersionString` is `VERSION` for stable or `VERSION-nightly.<build>+<commit>` for nightly, `CFBundleVersion` is the build number (the commit count), `PatchbayUpdateFeed` is the channel's update feed, and a nightly switches to the nightly icon. The build number and commit never enter a Nix derivation, so a commit that changes no source reuses the cached app. The script then signs the m1ddc helper and the app with the Developer ID under the hardened runtime, notarises and staples the app, and writes `Patchbay-macos-arm64.zip` and `Patchbay-macos-arm64.dmg` (signed, notarised and stapled, with a background that shows where to drag the app) and `update.json` to `dist`. The ZIP is what the in-app updater installs; the DMG is for downloading by hand, since opening a ZIP leaves the app in Downloads, where App Translocation stops it updating itself.

`.github/workflows/package.yml` runs `just package-release <channel>` in one job for both channels, then publishes the three files: stable creates the tag's release with changelogithub and uploads them to it, so `releases/latest/download/update.json` is the stable feed; nightly replaces them on the `nightly` prerelease and moves the `nightly` tag with the release App's token. Its `homebrew` job then updates the channel's cask in the Homebrew tap.

Try a bundle locally with `just package` (nightly, ad-hoc signed) or `just package stable "Developer ID Application: …"`; `just package-release <channel>` also notarises and needs the variables below.

## Release App

1. Install the release GitHub App for this repository with **Contents** and **Pull requests** read/write and **Issues** read permission. Also install it for [`x-ryoppippi/homebrew-tap`](https://github.com/x-ryoppippi/homebrew-tap) with **Contents** read/write permission. Store its client ID and private key as `RELEASE_APP_CLIENT_ID` and `RELEASE_APP_PRIVATE_KEY`. The App token lets release pull requests run CI and the release update the tap.
2. Enable **Allow GitHub Actions to create and approve pull requests** under **Settings → Actions → General**. Ensure Blacksmith runners are available and the pinned actions are permitted.
3. Review the files in `.github/rulesets/` and `.github/actions-policies/` after Actions has reported the required checks. Run `just repo-rules-diff` to inspect drift. The policies take effect when you run `just repo-rules-apply`. Once applied, the main ruleset prevents deletion and force pushes. GitHub blocks `pull_request_target` in public repositories unless an [Actions policy](https://docs.github.com/en/actions/reference/security/securely-using-pull_request_target#default-policy-for-pull_request_target) allows it, and the Nightly on merge workflow needs that event to see the `nightly` label on merged pull requests. `.github/actions-policies/nightly-on-merge.json`, the body GitHub's [Actions policies API](https://docs.github.com/en/rest/actions/policies) takes, allows it for `nightly-on-merge.yml` alone; without it the workflow fails to start.
4. Once applied, the tag rulesets allow only the installed `x-ryoppippi-release` App to create release tags. The nightly workflow uses a repository-scoped installation token with **Contents** write permission to move `nightly`. Applying the rulesets also prevents everyone, including the App, from deleting either kind of tag or moving any `v*` tag. Keep GitHub immutable releases off for the rolling nightly prerelease.
5. Create the `nightly` label with the description `Publish a nightly when this merges`.

## Signing and notarisation

The repository has `DEVELOPER_ID_P12` (base64-encoded Developer ID Application certificate and key), `DEVELOPER_ID_P12_PASSWORD`, `NOTARY_KEY` (the App Store Connect API key's `.p8` contents), `NOTARY_KEY_ID` and `NOTARY_ISSUER`. All five secrets are required. The packaging job imports the certificate into a temporary keychain, which it always deletes at the end, and passes the notary key to `scripts/package-app.nu` as `NOTARY_KEY_PATH`, `NOTARY_KEY_ID` and `NOTARY_ISSUER`.

## Distribution

Download the ZIP or DMG from the [latest stable release](https://github.com/x-ryoppippi/patchbay/releases/latest) or the [nightly prerelease](https://github.com/x-ryoppippi/patchbay/releases/tag/nightly). To install with Homebrew, run `brew install --cask x-ryoppippi/tap/patchbay`, or `brew install --cask x-ryoppippi/tap/patchbay@nightly` for nightly.

### Homebrew

`packaging/homebrew/Casks` holds the casks for the [`x-ryoppippi/homebrew-tap`](https://github.com/x-ryoppippi/homebrew-tap) repository; edit them here, not in the tap. After each build is published, `package.yml`'s `homebrew` job runs `just homebrew-tap` (`scripts/homebrew-tap.nu`), which reads the published build with the workflow's token and commits that channel's cask to the tap with a release App token scoped to the tap (`TAP_TOKEN`; without it, the ambient `gh` login). `patchbay@nightly` always downloads the current nightly, so a nightly copies it unchanged. `patchbay` leaves out its version and checksum; a stable release takes both from its `update.json`. The job leaves the tap alone when the build is no longer the published one (a newer release, or a `nightly` tag that has moved on), so re-running a failed job never brings back an older cask. Both casks declare `auto_updates`, so `brew upgrade` leaves installed copies to the app.
