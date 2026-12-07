<div align="center">
    <img src="./packaging/icon.svg" alt="Patchbay icon" width="112" height="112">
    <h1>Patchbay</h1>
    <p><strong>The right microphone, speakers and display controls, one click from the menu bar.</strong></p>
    <p>
        <a href="./docs/guide.md">Guide</a> ·
        <a href="https://github.com/x-ryoppippi/patchbay/releases/latest">Download</a> ·
        <a href="./docs/development.md">Development</a>
    </p>
    <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/images/overview-dark.png">
        <img src="./docs/images/overview-light.png" alt="Patchbay with the Audio and Displays sections open, showing device lists, volume sliders, display brightness and resolution" width="360">
    </picture>
</div>

## Why Patchbay

- **Always the right device.** Switch inputs and outputs yourself, or let your priority order choose.
- **Bluetooth without the detour.** Connect paired headphones and speakers with a double-click.
- **Your monitor, too.** Volume, brightness and resolution from the panel or the Mac’s hardware keys.
- **Know when you are heard.** A brief alert when a microphone, or optionally a speaker, starts being used.
- **Keyboard first.** Switch, reorder and adjust without reaching for the mouse.

## Install

```sh
brew install --cask x-ryoppippi/tap/patchbay
```

Requires an Apple silicon Mac running macOS 26 or later. You can also download the signed and notarised DMG or ZIP from the [latest release](https://github.com/x-ryoppippi/patchbay/releases/latest) and move the app to Applications, or [build it from source](./docs/development.md). For builds of the latest `main`, install `x-ryoppippi/tap/patchbay@nightly` or use the [nightly prerelease](https://github.com/x-ryoppippi/patchbay/releases/tag/nightly).

Everything else is in the [user guide](./docs/guide.md). [Displays](./docs/displays.md) and [AirPods Stereo HFP](./docs/airpods-stereo-hfp.md) have their own pages. The [responsiveness design](./docs/performance.md) and [release process](./docs/releasing.md) are documented alongside it.

Inspired by [AudioPriorityBar](https://github.com/tobi/AudioPriorityBar), [BetterDisplay](https://github.com/waydabber/BetterDisplay) and [other projects](./docs/inspiration.md).

[MIT licence](./LICENSE).
