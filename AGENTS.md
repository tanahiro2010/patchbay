# Patchbay

- Build and run targeted tests locally with Nix and Xcode’s Swift toolchain while iterating. Let PR CI run the full `just ci-check` and `just ci-build` suite instead of running them locally before opening a PR.
- Write shell logic in Nushell. Keep the app's bundle ID `com.ryoppippi.patchbay`.
- Use fixture data for picker tests. Never stop or replace a user's running app to run native E2E.
- Attach screenshots to pull requests that change what the app shows. To see a change running on a real Mac, use the [verify-on-testbox skill](./.agents/skills/verify-on-testbox/SKILL.md).
- Keep picker behaviour in PatchbayCore, native I/O in PatchbayHardware and AppKit views in PatchbayApp. See [Architecture](docs/development.md#architecture) for target responsibilities.
- Follow Conventional Commits. Stage explicit paths.
- Publishing, tagging, workflow dispatch and changes to repository settings require the owner's explicit authorisation. See [Releasing](docs/releasing.md).
