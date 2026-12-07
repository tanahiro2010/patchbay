# Patchbay

- Build and test with Nix or the pinned Rust toolchain. Use `just ci-check` and `just ci-build` for the CI checks.
- Write shell logic in Nushell. Keep the app's bundle ID `com.ryoppippi.patchbay`.
- Use fixture data for picker tests. Never stop or replace a user's running app to run native E2E.
- Before opening a pull request that could change the app, verify the change on a Testbox and put a video of it in the body, with the [verify-on-testbox skill](./.agents/skills/verify-on-testbox/SKILL.md). Don't open it without that.
- Keep Rune's Cargo dependencies and patches, Cargo.lock and the flake source pin in step.
- Put shared data in types, picker behaviour in core, Rune views in ui and native I/O in the hardware crates or app. See [Architecture](docs/development.md#architecture) for dependency rules and checks.
- Follow Conventional Commits. Stage explicit paths.
- Publishing, tagging, workflow dispatch and changes to repository settings require the owner's explicit authorisation. See [Releasing](docs/releasing.md).
