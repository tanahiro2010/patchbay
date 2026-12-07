# Releasing

Patchbay publishes signed and notarised macOS builds on the stable and nightly channels.

## Nightly channel

**Nightly** checks main every six hours and skips a commit the moving `nightly` tag already points to. Both scheduled and manual nightlies require the CI workflow for the exact push to main to have completed successfully. A manual run can rebuild an already published commit. The packaging job signs and notarises a ZIP and a DMG and publishes them as a prerelease. Settings shows **Nightly** and the short commit.

## Stable channel

tagpr uses the release GitHub App to open a release PR against main with the next `VERSION`. Once CI passes and the owner merges the PR, tagpr creates the corresponding `v` tag. The workflow packages the stable app, creates a draft with changelogithub and publishes it after uploading the signed assets. Settings shows the version from `VERSION`.

For local packaging, `just package-release nightly` creates ad-hoc-signed ZIP and DMG files under `dist`. `just package-release stable` selects the stable build. CI adds Developer ID signing and notarisation.

## Release App

1. Install the release GitHub App for this repository with **Contents** and **Pull requests** read/write and **Issues** read permission. Store its client ID and private key as `RELEASE_APP_CLIENT_ID` and `RELEASE_APP_PRIVATE_KEY`. The App token lets release pull requests run CI.
2. Enable **Allow GitHub Actions to create and approve pull requests** under **Settings → Actions → General**. Ensure Blacksmith runners are available and the pinned actions are permitted.
3. Review the files in `.github/rulesets/` after Actions has reported the required checks. Run `just ruleset diff` to inspect drift. The policies take effect when you run `just ruleset apply`. Once applied, the main ruleset prevents deletion and force pushes.
4. Once applied, the tag rulesets allow only the installed `x-ryoppippi-release` App to create release tags. The nightly workflow uses a repository-scoped installation token with **Contents** write permission to move `nightly`. Applying the rulesets also prevents everyone, including the App, from deleting either kind of tag or moving any `v*` tag. Keep GitHub immutable releases off for the rolling nightly prerelease.

## Signing and notarisation

The repository has `DEVELOPER_ID_P12` (base64-encoded Developer ID Application certificate and key), `DEVELOPER_ID_P12_PASSWORD`, `NOTARY_KEY` (the App Store Connect API key's `.p8` contents), `NOTARY_KEY_ID` and `NOTARY_ISSUER`. All five secrets are required. An empty or missing credential fails packaging. The build runs on a separate runner. The signing runner imports the certificate and notarisation profile into a temporary keychain and removes them before publishing.

## Distribution

Download the ZIP or DMG from the [latest stable release](https://github.com/x-ryoppippi/patchbay/releases/latest) or the [nightly prerelease](https://github.com/x-ryoppippi/patchbay/releases/tag/nightly). To install nightly with Homebrew, run `brew install --cask x-ryoppippi/tap/patchbay@nightly`.
