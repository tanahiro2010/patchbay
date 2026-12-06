# Device Switcher

A keyboard-first macOS menu bar app for switching audio devices and seeing which hardware is actually in use. Built in Rust with [Rune](https://github.com/anomalyco/rune) and CoreAudio.

![Device Switcher with the input and output lists stacked vertically](docs/images/picker.png)

## Install

Requires an Apple silicon Mac running macOS 26 or later and GitHub access to this private repository.

```sh
gh auth setup-git
brew tap x-ryoppippi/device-switcher https://github.com/x-ryoppippi/device-switcher.git
brew trust --cask x-ryoppippi/device-switcher/device-switcher
brew install --cask x-ryoppippi/device-switcher/device-switcher
```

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

The input and output sliders follow the current macOS defaults and show which devices they control. Volume and mute are available when the device provides writable controls. The output slider reflects changes from the Mac’s volume keys. If macOS does not expose a monitor’s controls, the app can use DDC directly or through [BetterDisplay](https://betterdisplay.pro/) if it is running. Apps with their own device selection can continue to use a different device.

For a DDC monitor, enable **Listen to native audio keys** in BetterDisplay and target the display matching the current audio output. [BetterDisplay volume key setup](https://betterdisplay.pro/guide/tutorials/volume-keys-follow-audio-output/)

Click a row to select it, or drag it up or down to change its priority within its list.

### Bluetooth audio

Paired Bluetooth devices that the app has previously seen as an input or output stay in that priority list when disconnected. Double-click a dimmed row, or select it and press Return, to reconnect. Enable **Bluetooth disconnection** in **Settings** to add **Disconnect** to the right-click menu on connected rows.

### Displays

Expand **Displays** to adjust the hardware brightness of each compatible external monitor. Tab to a slider and use the arrow keys, or use ⌘[ and ⌘] for the selected monitor. The app uses DDC/CI directly on compatible connections.

![Displays expanded with separate brightness sliders](docs/images/displays.png)

## Settings and activity

Expand **Settings** below the device lists for the toggles. **Compact rows** reduces the spacing in the device list. Turn **Auto-switch by priority** on to switch to the first available device in each list. Reordering, connecting or disconnecting a device reapplies the priority for that list. **Current** shows the macOS default device, which you can also change manually. Priority is saved by device identity, so unplugging a device preserves its place. Use **Settings → Visible devices** to hide an input or output and restore it at the same priority. Automatic switching uses the first visible, available device.

![The Settings accordion expanded, with toggles for device activity](docs/images/settings.png)

**Microphone activity** is on by default. **Audio output activity** is optional. A brief popup appears under the menu bar icon when a device starts being used. Audio alerts use the active process routes reported by CoreAudio. The app reads activity metadata without opening capture streams.

![Microphone activity popup identifying the USB Audio Interface](docs/images/activity.png)

### AirPods Stereo HFP

Select an AirPods output row to see its experimental **Stereo HFP** toggle above Settings. Set the AirPods as your output, enable the toggle and let playback pause before starting a call. The panel reports **48 kHz Stereo HFP** once the profile and sample rate are verified. The app lets the call app open the microphone.

The feature is off by default and uses the private Bluetooth audio selector documented by [Airband](https://github.com/kaedendev/airband). Availability depends on the model, firmware and macOS Bluetooth state.

## Credits

- [AudioPriorityBar](https://github.com/tobi/AudioPriorityBar) inspired device priorities and automatic switching.
- [Airband](https://tangled.org/kaeden.codes/airband) inspired the AirPods Stereo HFP feature.
- [m1ddc](https://github.com/waydabber/m1ddc) provides direct DDC/CI control for external displays.

## Licence

[MIT](LICENSE).
