# User guide

- [The picker](#the-picker)
- [Keyboard](#keyboard)
- [Volume and mute](#volume-and-mute)
- [Hardware keys](#hardware-keys)
- [Bluetooth audio](#bluetooth-audio)
- [Displays](#displays)
- [Settings](#settings)
- [Activity alerts](#activity-alerts)
- [AirPods Stereo HFP](#airpods-stereo-hfp)
- [Upgrading from Device Switcher](#upgrading-from-device-switcher)
- [Why Patchbay](#why-patchbay)
- [Credits](#credits)

## The picker

Click the menu bar icon to open the picker beneath it. The **Audio** section groups microphones with input gain, and speakers and headphones with output volume. Collapse **Audio** when you only need display controls. **Audio** and **Displays** stay open or closed the way you last left them.

![Patchbay with input gain under the input list and output volume under the output list](images/picker-dark.png)

Click a row to select it, or drag it up or down to change its priority within its list. A filled device icon and semibold name mark the route in use. Hold ⌘ to reveal shortcut hints in place, or open **Settings → Keyboard Shortcuts** for the reference list.

The menu bar icon shows the current output, such as earbuds, headphones, a display or laptop speakers. Hover over it for the device name. Choose **Settings → Menu bar icon → Fixed** to keep the five bars.

## Keyboard

| Keys | Action |
| --- | --- |
| ↑ / ↓ | Move through the device list |
| ← / → | Jump to outputs or inputs |
| Return | Set the selected device as the macOS default when automatic switching is off, or connect a disconnected Bluetooth device |
| ⌘K / ⌘J or ⌘↑ / ⌘↓ | Move the selected device up or down in its priority list |
| ⌘− / ⌘= | Lower or raise the current output level by 5% |
| ⌘M | Toggle the current output mute |
| ⌘[ / ⌘] | Lower or raise the selected display’s brightness while **Displays** is expanded |
| ⌘, | Expand or collapse Settings |
| ⌘T | Turn **Auto-switch by priority** on or off |
| ⌘I | Turn **Microphone activity** alerts on or off |
| ⌘O | Turn **Audio output activity** alerts on or off |
| ⌘Q | Quit Patchbay |
| Esc | Close Settings or dismiss the picker |

## Volume and mute

The input and output sliders follow the current macOS defaults and show which devices they control. Volume and mute are available when the device provides writable controls. The output slider reflects changes the Mac’s volume keys make through CoreAudio, and follows compatible DDC outputs when **Hardware keys control the display** is on. Apps with their own device selection can continue to use a different device.

For a monitor with DDC/CI volume and mute, Patchbay can use those controls directly. When the monitor does not report its volume, Patchbay uses the last level it read or set for that display. With no saved level, the slider shows “—” until you set a level. Relative adjustments with the arrow keys or hardware keys start from 0% to avoid a loud first step.

## Hardware keys

In **Settings**, turn on **Hardware keys control the display**, then choose **Allow in System Settings** and grant Accessibility access to Patchbay.

- F10–F12 control mute and volume for a compatible DDC output that macOS cannot control.
- F1 and F2 adjust brightness on the compatible external DDC display under the pointer when macOS cannot dim it.
- Hold Option and Shift together for finer steps.

macOS handles other outputs and displays, as well as presses with Command, Control or Option alone. If another app such as BetterDisplay or MonitorControl also handles the hardware keys, turn off its key handling so only one app responds.

## Bluetooth audio

Paired Bluetooth audio devices appear in the relevant priority lists when macOS reports their audio capabilities or Patchbay has seen their routes. Double-click a disconnected row, press Return with it selected, or choose **Connect** from its right-click menu. If the connection fails, hover over **Couldn't connect** to see the error. Enable **Bluetooth disconnection** in **Settings** to add **Disconnect** to the right-click menu on connected rows.

## Displays

Expand **Displays** to adjust the active MacBook screen and compatible external monitors individually. Tab to a slider and use the arrow keys, or use ⌘[ and ⌘] for the selected display. On external monitors the app uses DDC/CI directly on compatible connections.

Pick each display’s scaled (“looks like”) resolution. macOS saves the choice as it does in System Settings.

![Displays expanded with brightness sliders and resolution pickers](images/displays-dark.png)

## Settings

Expand **Settings** below the device lists.

- **Device text size** has 11- and 14-point options, and **Compact rows** reduces row spacing.
- **Auto-switch by priority** keeps the first visible, available device as the macOS default for its list. With it off, press Return to switch manually. Priority is saved by device identity, so unplugging a device preserves its place.
- **Skip built-in mic when lid is closed** dims the built-in input and skips it even when **Auto-switch by priority** is off. If the built-in mic is the default, the highest-priority eligible input takes over when one is available.
- **Hardware keys control the display** lets the Mac’s media keys adjust a compatible DDC monitor and requires Accessibility access. See [Hardware keys](#hardware-keys).
- **Menu bar icon** shows the current **Output device**, or stays **Fixed** on the five bars.
- **Panel opacity** sets how much the panel tints the Liquid Glass behind it. Lower values show more of the desktop, and higher values make text easier to read. With **Reduce Transparency** on in System Settings, the panel stays opaque.
- On a nightly build, **Settings** shows **Nightly** and the commit it was built from.
- **Visible devices** groups devices by name. Use the microphone and speaker switches to hide inputs and outputs independently and restore them at the same priority. A hidden device remains listed while it is in use.

![Settings expanded with microphone and speaker switches beside each device name, above the keyboard shortcut reference](images/settings-dark.png)

## Activity alerts

**Microphone activity** is on by default. **Audio output activity** is optional. A brief popup appears under the menu bar icon when a device starts being used. Audio alerts use the active process routes reported by CoreAudio. The app reads activity metadata without opening capture streams.

![Microphone activity popup identifying the USB Audio Interface](images/activity-dark.png)

## AirPods Stereo HFP

Set compatible AirPods as your output to see the experimental **Stereo HFP** toggle under that row. Enable the toggle and let playback pause before starting a call. The app lets the call app open the microphone.

The feature is off by default and uses the private Bluetooth audio selector documented by [Airband](https://github.com/kaedendev/airband). Availability depends on the model, firmware and macOS Bluetooth state.

## Upgrading from Device Switcher

Patchbay was previously called Device Switcher. It is a separate app to macOS, so set it up once:

1. Quit Device Switcher and remove it. Two copies running at once each add a menu bar item and both react to the hardware keys. If you installed it with Homebrew, switch casks:

   ```sh
   brew uninstall --cask device-switcher@nightly
   brew install --cask x-ryoppippi/tap/patchbay@nightly
   ```

   Otherwise, move Device Switcher from Applications to the Bin.
2. Open Patchbay. On first launch, it copies your device priorities and remembered display audio levels from Device Switcher. The originals stay in place, so an older version still finds them. If your priorities cannot be copied, Patchbay shows the error and saves nothing until you change a setting, then tries again at the next launch.
3. If you use **Hardware keys control the display**, choose **Allow in System Settings** and grant Accessibility access to Patchbay. You can remove Device Switcher from **Privacy & Security → Accessibility**.

## Why Patchbay

Patchbay started from a wish to have device priorities and automatic switching as free, open-source software that anyone can read, build and improve, signed and notarised so it opens like any other Mac app.

It also brings together jobs that used to take several menu bar apps. Audio priorities, Bluetooth connections, display volume, brightness and resolution, and microphone activity alerts all live in one panel, with one set of keyboard shortcuts and one place to change settings.

## Credits

- [Rune](https://github.com/anomalyco/rune) draws the picker and menu bar icon.
- [AudioPriorityBar](https://github.com/tobi/AudioPriorityBar) inspired device priorities and automatic switching.
- [Airband](https://tangled.org/kaeden.codes/airband) inspired the AirPods Stereo HFP feature.
- [m1ddc](https://github.com/waydabber/m1ddc) provides direct DDC/CI control for external displays.
