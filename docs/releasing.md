# Releasing

Device Switcher has Developer ID signing and notarisation configured. The rolling nightly prerelease is the download channel for repository members until the owner merges tagpr's `0.1.0` release PR.

## Nightly channel

**Nightly** checks main every six hours and skips a commit the moving `nightly` tag already points to. The **Nightly on merge** workflow requests a build when a pull request merges with the `nightly` label or gets that label after merging. The packaging job signs and notarises a ZIP and a DMG and publishes them as a prerelease. Settings shows **Nightly** and the short commit.

## Stable channel

tagpr runs on main through the release GitHub App. `VERSION` starts at the unreleased baseline `0.0.0`. Its post-version hook makes the first release PR propose `0.1.0`, and subsequent PRs use tagpr's usual increment rules. Once CI passes and the owner merges the release PR, tagpr creates the corresponding `v` tag and the same workflow packages the stable app. Settings shows the version from `VERSION`.

For local packaging, `just package-release nightly` creates ad-hoc-signed ZIP and DMG files under `dist`. `just package-release stable` selects the stable build. CI adds Developer ID signing and notarisation.

## Release App

1. Install the release GitHub App for this repository with **Contents** and **Pull requests** read/write and **Issues** read permission. Store its client ID and private key as `RELEASE_APP_CLIENT_ID` and `RELEASE_APP_PRIVATE_KEY`. The App token lets release pull requests run CI.
2. Enable **Allow GitHub Actions to create and approve pull requests** under **Settings → Actions → General**. Ensure Blacksmith runners are available and the pinned actions are permitted.
3. Create the `nightly` label. Review and apply `.github/rulesets/main.json` after Actions has reported the required check names. Use `just ruleset diff` to inspect drift and `just ruleset apply` to reconcile it.
4. Keep the `nightly` tag movable and allow the release App to create version tags. GitHub immutable releases must be off for the rolling nightly prerelease.

## Signing and notarisation

The repository has `DEVELOPER_ID_P12` (base64-encoded Developer ID Application certificate and key), `DEVELOPER_ID_P12_PASSWORD`, `NOTARY_KEY` (the App Store Connect API key's `.p8` contents), `NOTARY_KEY_ID` and `NOTARY_ISSUER`. The packaging workflow skips with a notice if any signing secret is missing. An App-enabled tagpr run can still create the version tag.

## Distribution

Download the signed and notarised ZIP and DMG from the [nightly prerelease](https://github.com/x-ryoppippi/device-switcher/releases/tag/nightly). Stable downloads will appear on the private repository's Releases page after the first versioned release. The previous Homebrew cask depended on a deleted Git tag. A future cask can use the first stable release's signed artefact after private repository download access is verified.
