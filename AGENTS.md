# Device Switcher

- Build and test with Nix or the pinned Rust toolchain. Use `just ci-check` and `just ci-build` for the CI checks.
- Write shell logic in Nushell. Keep the app's bundle ID `com.ryoppippi.audio-switcher`.
- Use fixture data for picker tests. Never stop or replace a user's running app to run native E2E.
- Keep Rune's Cargo dependencies and patches, Cargo.lock and the flake source pin in step.
- Follow Conventional Commits. Stage explicit paths.
- Publishing, tagging, workflow dispatch and changes to repository settings require the owner's explicit authorisation. See [Releasing](docs/releasing.md).
