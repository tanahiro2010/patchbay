# Device Switcher

A keyboard-first macOS menu bar app for switching audio devices and seeing which hardware is actually in use. Built in Rust with [Rune](https://github.com/anomalyco/rune), CoreAudio and CoreMediaIO.

![Device Switcher with the output and input lists side by side](media/picker.png)

## Switch and adjust

Click the menu bar icon to open the picker beneath it. The default keyboard shortcut is **Control–Option–Shift–Space**. To change it, expand **Settings**, select **Open shortcut**, then press the new key combination. Speakers, headphones and other outputs share the left column. Microphones share the right column. Type a device name or a term such as `input` or `output` to filter both lists.

| Keys | Action |
| --- | --- |
| ↑ / ↓ | Move through the results |
| ← / → | Jump to the left or right column when the search is empty |
| Return | Set the selected device as the macOS default for its direction |
| ⌘↑ / ⌘↓ | Change the selected device's priority |
| ⌘− / ⌘= | Lower or raise its level by 5% |
| ⌘M | Toggle its hardware mute |
| ⌘, | Expand or collapse Settings |
| Esc | Close Settings or dismiss the picker |

Level and mute controls are available when the device exposes writable CoreAudio controls for that direction. Apps with their own device selection can continue to use a different device.

## Settings and activity

Expand **Settings** below the device lists for the toggles. Turn **Auto-switch by priority** on to use the highest-ranked available device when that direction's connected device list changes. Priority is saved by device identity, so unplugging a device preserves its place.

![The Settings accordion expanded, with toggles for device activity](media/settings.png)

**Microphone activity** is on by default. **Audio output activity** and **Camera activity** are optional. A brief popup appears under the menu bar icon when a device starts being used. Audio alerts use the active process routes reported by CoreAudio. The app reads activity metadata without opening capture streams.

![Microphone activity popup identifying the USB Audio Interface](media/activity.png)

### Camera activity

Turn on **Settings → Camera activity** to see a **CAMERA IN USE** popup when macOS reports that a camera has started running. The popup shows the device name reported by CoreMediaIO, for example **FaceTime HD Camera** or **Logitech BRIO**. Choose which camera to use in the app that opens it.

### AirPods Stereo HFP

The experimental **AirPods Stereo HFP** toggle requests the high-quality Bluetooth call profile on compatible AirPods. Select the AirPods as your output, enable the toggle and let playback pause before starting a call. Settings reports **48 kHz Stereo HFP** once the actual profile and sample rate are verified. The app lets the call app open the microphone.

The feature is off by default and uses the private Bluetooth audio selector documented by [Airband](https://github.com/kaedendev/airband). Availability depends on the model, firmware and macOS Bluetooth state.

## Build and test

Requires an Apple silicon Mac running macOS 26 or later and Nix. The local build runs without a Developer ID signature or notarisation.

```sh
nix build .#app
open "$(realpath result)"
```

Use `nix develop` for development. The Blacksmith workflow runs formatting checks, Rust tests, the keyboard E2E against fixture devices, and builds a zipped app bundle.

```sh
nix develop --command cargo test --locked
nix develop --command bash scripts/check-picker.sh
```

The README images are captured from Rune's headless fixtures. The live windows use macOS Liquid Glass.

## Licence

[MIT](LICENSE).
