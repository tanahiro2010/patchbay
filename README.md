# Device Switcher

A keyboard-first macOS menu bar app for switching audio devices and seeing which hardware is actually in use. Built in Rust with [Rune](https://github.com/anomalyco/rune) and CoreAudio.

![Device Switcher with input gain under the input list and output volume under the output list](docs/images/picker-dark.png)

## Install

Requires an Apple silicon Mac running macOS 26 or later and GitHub access to this private repository.

Download the signed and notarised DMG or ZIP from the [nightly prerelease](https://github.com/x-ryoppippi/device-switcher/releases/tag/nightly). Move the app to Applications. Settings shows **Nightly** and the commit it was built from.

For an unsigned fallback, download **Device-Switcher-macos-arm64** from a successful main-branch [CI run](https://github.com/x-ryoppippi/device-switcher/actions/workflows/ci.yml). You can also [build from source](docs/development.md).

## Switch and adjust

Click the menu bar icon to open the picker beneath it. The **Audio** section groups microphones with input gain, and speakers and headphones with output volume. Collapse **Audio** when you only need display controls.

| Keys | Action |
| --- | --- |
| ↑ / ↓ | Move through the device list |
| ← / → | Jump to outputs or inputs |
| Return | Set the selected device as the macOS default when automatic switching is off |
| ⌘K / ⌘J or ⌘↑ / ⌘↓ | Move the selected device up or down in its priority list |
| ⌘− / ⌘= | Lower or raise the current output level by 5% |
| ⌘M | Toggle the current output mute |
| ⌘, | Expand or collapse Settings |
| Esc | Close Settings or dismiss the picker |

The input and output sliders follow the current macOS defaults and show which devices they control. Volume and mute are available when the device provides writable controls. The output slider reflects changes the Mac’s volume keys make through CoreAudio. For a monitor with DDC/CI volume and mute, Device Switcher can use those controls directly. It can also use [BetterDisplay](https://betterdisplay.pro/) if it is running. Apps with their own device selection can continue to use a different device.

For a DDC monitor, enable **Listen to native audio keys** in BetterDisplay and target the display matching the current audio output. [BetterDisplay volume key setup](https://betterdisplay.pro/guide/tutorials/volume-keys-follow-audio-output/)

Click a row to select it, or drag it up or down to change its priority within its list. A filled device icon and semibold name mark the route in use. Hold ⌘ to reveal shortcut hints in place, or open **Settings → Keyboard Shortcuts** for the reference list.

### Bluetooth audio

Paired Bluetooth audio devices appear in the relevant priority lists when macOS reports their audio capabilities or Device Switcher has seen their routes. Double-click a disconnected row, press Return with it selected, or choose **Connect** from its right-click menu. If the connection fails, hover over **Couldn't connect** to see the error. Enable **Bluetooth disconnection** in **Settings** to add **Disconnect** to the right-click menu on connected rows.

### Displays

Expand **Displays** to adjust the active MacBook screen and compatible external monitors individually. Tab to a slider and use the arrow keys, or use ⌘[ and ⌘] for the selected display. On external monitors the app uses DDC/CI directly on compatible connections.

![Displays expanded with separate brightness sliders](docs/images/displays-dark.png)

## Settings and activity

Expand **Settings** below the device lists. **Compact rows** reduces row spacing, and **Device text size** has 11- and 14-point options. Turn **Auto-switch by priority** on to keep the first visible, available device as the macOS default for its list. With automatic switching off, press Return to switch manually. Priority is saved by device identity, so unplugging a device preserves its place. Use **Settings → Visible devices** to hide an input or output and restore it at the same priority. A hidden device remains listed while it is in use.

**Dim built-in mic when lid is closed** dims the built-in input and skips it when choosing a default microphone.

![Settings expanded with device activity toggles and the keyboard shortcut reference](docs/images/settings-dark.png)

**Microphone activity** is on by default. **Audio output activity** is optional. A brief popup appears under the menu bar icon when a device starts being used. Audio alerts use the active process routes reported by CoreAudio. The app reads activity metadata without opening capture streams.

![Microphone activity popup identifying the USB Audio Interface](docs/images/activity-dark.png)

### AirPods Stereo HFP

Set compatible AirPods as your output to see the experimental **Stereo HFP** toggle under that row. Enable the toggle and let playback pause before starting a call. The app lets the call app open the microphone.

The feature is off by default and uses the private Bluetooth audio selector documented by [Airband](https://github.com/kaedendev/airband). Availability depends on the model, firmware and macOS Bluetooth state.

## Credits

- [AudioPriorityBar](https://github.com/tobi/AudioPriorityBar) inspired device priorities and automatic switching.
- [Airband](https://tangled.org/kaeden.codes/airband) inspired the AirPods Stereo HFP feature.
- [m1ddc](https://github.com/waydabber/m1ddc) provides direct DDC/CI control for external displays.

## Licence

[MIT](LICENSE).
