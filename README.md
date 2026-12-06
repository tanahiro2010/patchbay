<img src="packaging/icon.svg" width="96" height="96" alt="">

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

The input and output sliders follow the current macOS defaults and show which devices they control. Volume and mute are available when the device provides writable controls. The output slider reflects changes the Mac’s volume keys make through CoreAudio and follows compatible DDC outputs when **Hardware keys control the display** is on. For a monitor with DDC/CI volume and mute, Device Switcher can use those controls directly. Apps with their own device selection can continue to use a different device.

When a monitor does not report its volume, Device Switcher uses the last level it read or set for that display. With no saved level, the slider shows “—” until you set a level. Relative adjustments with the arrow keys or hardware keys start from 0% to avoid a loud first step.

In **Settings**, turn on **Hardware keys control the display**, then choose **Allow in System Settings** and grant Accessibility access to Device Switcher. F10–F12 control mute and volume for a compatible DDC output that macOS cannot control. F1 and F2 adjust the compatible external DDC display under the pointer. macOS handles other outputs and displays, as well as presses with Command, Control or Option alone. Hold Option and Shift together for finer steps. If another app such as BetterDisplay or MonitorControl also handles the hardware keys, turn off its key handling so only one app responds.

Click a row to select it, or drag it up or down to change its priority within its list. A filled device icon and semibold name mark the route in use. Hold ⌘ to reveal shortcut hints in place, or open **Settings → Keyboard Shortcuts** for the reference list.

### Bluetooth audio

Paired Bluetooth audio devices appear in the relevant priority lists when macOS reports their audio capabilities or Device Switcher has seen their routes. Double-click a disconnected row, press Return with it selected, or choose **Connect** from its right-click menu. If the connection fails, hover over **Couldn't connect** to see the error. Enable **Bluetooth disconnection** in **Settings** to add **Disconnect** to the right-click menu on connected rows.

### Displays

Expand **Displays** to adjust the active MacBook screen and compatible external monitors individually. Tab to a slider and use the arrow keys, or use ⌘[ and ⌘] for the selected display. On external monitors the app uses DDC/CI directly on compatible connections. With **Hardware keys control the display** on, F1 and F2 adjust brightness on the external DDC monitor under the pointer when macOS cannot dim it. Pick each display’s scaled (“looks like”) resolution and macOS saves the choice as it does in System Settings.

![Displays expanded with brightness sliders and resolution pickers](docs/images/displays-dark.png)

## Settings and activity

The menu bar icon shows the current output, such as earbuds, headphones, a display or laptop speakers. Hover over it for the device name. Choose **Settings → Menu bar icon → Fixed** to keep the five bars.

Expand **Settings** below the device lists. **Compact rows** reduces row spacing, and **Device text size** has 11- and 14-point options. Turn **Auto-switch by priority** on to keep the first visible, available device as the macOS default for its list. With automatic switching off, press Return to switch manually. Priority is saved by device identity, so unplugging a device preserves its place. **Settings → Visible devices** groups devices by name. Use the microphone and speaker switches to hide inputs and outputs independently and restore them at the same priority. A hidden device remains listed while it is in use.

**Skip built-in mic when lid is closed** dims the built-in input and skips it even when Auto-switch by priority is off. If the built-in mic is the default, the highest-priority eligible input takes over when one is available.

**Hardware keys control the display** lets the Mac’s media keys adjust a compatible DDC monitor and requires Accessibility access.

![Settings expanded with microphone and speaker switches beside each device name, above the keyboard shortcut reference](docs/images/settings-dark.png)

**Microphone activity** is on by default. **Audio output activity** is optional. A brief popup appears under the menu bar icon when a device starts being used. Audio alerts use the active process routes reported by CoreAudio. The app reads activity metadata without opening capture streams.

![Microphone activity popup identifying the USB Audio Interface](docs/images/activity-dark.png)

### AirPods Stereo HFP

Set compatible AirPods as your output to see the experimental **Stereo HFP** toggle under that row. Enable the toggle and let playback pause before starting a call. The app lets the call app open the microphone.

The feature is off by default and uses the private Bluetooth audio selector documented by [Airband](https://github.com/kaedendev/airband). Availability depends on the model, firmware and macOS Bluetooth state.

## Development

See the [development guide](docs/development.md) and [picker responsiveness design](docs/performance.md).

## Credits

- [AudioPriorityBar](https://github.com/tobi/AudioPriorityBar) inspired device priorities and automatic switching.
- [Airband](https://tangled.org/kaeden.codes/airband) inspired the AirPods Stereo HFP feature.
- [m1ddc](https://github.com/waydabber/m1ddc) provides direct DDC/CI control for external displays.

## Licence

[MIT](LICENSE).
