# Device Switcher

A keyboard-first macOS menu bar app for switching audio devices and seeing which hardware is actually in use. Built in Rust with [Rune](https://github.com/anomalyco/rune) and CoreAudio.

![Device Switcher with the output and input lists stacked vertically](docs/images/picker.png)

## Switch and adjust

Click the menu bar icon to open the picker beneath it. Available speakers, headphones and other outputs are listed above available microphones.

| Keys | Action |
| --- | --- |
| ↑ / ↓ | Move through the device list |
| ← / → | Jump to outputs or inputs |
| Return | Set the selected device as the macOS default when automatic switching is off |
| ⌘K / ⌘J or ⌘↑ / ⌘↓ | Move the selected device up or down in its priority list |
| ⌘− / ⌘= | Lower or raise its level by 5% |
| ⌘M | Toggle its hardware mute |
| ⌘, | Expand or collapse Settings |
| Esc | Close Settings or dismiss the picker |

The volume slider and mute button are available when the device exposes writable CoreAudio controls for that direction. Apps with their own device selection can continue to use a different device.

Click a row to select it, or drag it up or down to change its priority within its list.

## Settings and activity

Expand **Settings** below the device lists for the toggles. **Compact rows** reduces the spacing in the device list. Turn **Auto-switch by priority** on to switch to the first available device in each list. Reordering, connecting or disconnecting a device reapplies the priority for that list. **Current** shows the macOS default device, which you can also change manually. Priority is saved by device identity, so unplugging a device preserves its place. Use **Settings → Visible devices** to hide an input or output and restore it at the same priority. Automatic switching uses the first visible, available device.

![The Settings accordion expanded, with toggles for device activity](docs/images/settings.png)

**Microphone activity** is on by default. **Audio output activity** is optional. A brief popup appears under the menu bar icon when a device starts being used. Audio alerts use the active process routes reported by CoreAudio. The app reads activity metadata without opening capture streams.

![Microphone activity popup identifying the USB Audio Interface](docs/images/activity.png)

### AirPods Stereo HFP

Select an AirPods output row to see its experimental **Stereo HFP** toggle above Settings. Set the AirPods as your output, enable the toggle and let playback pause before starting a call. The panel reports **48 kHz Stereo HFP** once the profile and sample rate are verified. The app lets the call app open the microphone.

The feature is off by default and uses the private Bluetooth audio selector documented by [Airband](https://github.com/kaedendev/airband). Availability depends on the model, firmware and macOS Bluetooth state.

## Build and test

Requires an Apple silicon Mac running macOS 26 or later and Nix. The local build runs without a Developer ID signature or notarisation.

```sh
nix build .#app
open "$(realpath result)"
```

Enter `nix develop` to load the pinned Rust toolchain and install the repository hooks. If you use direnv, run `direnv allow` once.

```sh
just ci-check
just ci-build
just hawk
```

The release build uses Crane to cache external dependencies and the audio crate separately from the picker. Hawk uses its matching Rust driver. Blacksmith builds the app, then downloads that bundle in a separate macOS job for native E2E and the Rune fixture tests. The run provides the app archive, accessibility snapshots and screenshots. Hestia cache GC runs daily and supports a manual dry run.

The manual `tagpr` workflow prepares release pull requests when the release GitHub App is configured. CI builds are available from the private repository's Actions tab.

The README images are captured from Rune's headless fixtures. The live windows use macOS Liquid Glass.

## Credits

- [AudioPriorityBar](https://github.com/tobi/AudioPriorityBar) inspired device priorities and automatic switching.
- [Airband](https://tangled.org/kaeden.codes/airband) inspired the AirPods Stereo HFP feature.

## Licence

[MIT](LICENSE).
