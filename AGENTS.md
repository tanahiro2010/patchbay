# Patchbay

- Build and run targeted tests locally with Nix or the pinned Rust toolchain while iterating. Let PR CI run the full `just ci-check` and `just ci-build` suite instead of running them locally before opening a PR.
- Write shell logic in Nushell. Keep the app's bundle ID `com.ryoppippi.patchbay`.
- Use fixture data for picker tests. Never stop or replace a user's running app to run native E2E.
- Attach screenshots to pull requests that change what the app shows. To see a change running on a real Mac, use the [verify-on-testbox skill](./.agents/skills/verify-on-testbox/SKILL.md).
- Put shared data in types, picker behaviour in core, Rune views in ui and native I/O in the hardware crates or app. See [Architecture](docs/development.md#architecture) for dependency rules and checks.
- Follow Conventional Commits. Stage explicit paths.
- Publishing, tagging, workflow dispatch and changes to repository settings require the owner's explicit authorisation. See [Releasing](docs/releasing.md).
