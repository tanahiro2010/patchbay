# User guide

To read why Patchbay exists and which projects it builds on, see [Inspiration](inspiration.md).

- [The picker](#the-picker)
- [Keyboard](#keyboard)
- [Volume and mute](#volume-and-mute)
- [Hardware keys](#hardware-keys)
- [Bluetooth audio](#bluetooth-audio)
- [Displays](#displays)
- [Settings](#settings)
- [Activity alerts](#activity-alerts)
- [AirPods Stereo HFP](#airpods-stereo-hfp)

## The picker

Click the menu bar icon to open the picker beneath it. Click the icon again to close the whole picker, even with **Settings** open. The **Audio** section groups microphones with input gain, and speakers and headphones with output volume. Collapse **Audio** when you only need display controls. **Audio** and **Displays** stay open or closed the way you last left them.

<picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/picker-dark.png">
    <img src="images/picker-light.png" alt="Patchbay with input gain under the input list and output volume under the output list" width="360">
</picture>

Click a row to select it, or drag it up or down to change its priority within its list. A filled device icon and semibold name mark the route in use. Hold ⌘ to reveal shortcut hints in place, or open **Settings → Keyboard Shortcuts** for the reference list.

The menu bar icon shows the current output, such as earbuds, headphones, a display or laptop speakers. Hover over it for the device name. Choose **Settings → Menu bar icon → Default** to keep the five bars.

## Keyboard

| Keys               | Action                                                                                                                   |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------ |
| ↑ / ↓              | Move through the device list                                                                                             |
| ← / →              | Jump to outputs or inputs                                                                                                |
| Return             | Set the selected device as the macOS default when automatic switching is off, or connect a disconnected Bluetooth device |
| ⌘K / ⌘J or ⌘↑ / ⌘↓ | Move the selected device up or down in its priority list                                                                 |
| ⌘− / ⌘=            | Lower or raise the current output level by 5%                                                                            |
| ⌘M                 | Toggle the current output mute                                                                                           |
| ⌘[ / ⌘]            | Lower or raise the selected display’s brightness while **Displays** is expanded                                          |
| ⌘,                 | Expand or collapse Settings                                                                                              |
| ⌘T                 | Turn **Auto-switch by priority** on or off                                                                               |
| ⌘I                 | Turn **Microphone activity** alerts on or off                                                                            |
| ⌘O                 | Turn **Audio output activity** alerts on or off                                                                          |
| Esc                | Close Settings or dismiss the picker                                                                                     |

## Volume and mute

The input and output sliders follow the current macOS defaults and show which devices they control. Volume and mute are available when the device provides writable controls. The output slider reflects changes the Mac’s volume keys make through CoreAudio, and follows compatible DDC outputs when **Hardware keys control the display** is on. Apps with their own device selection can continue to use a different device.

For a monitor whose speakers macOS cannot adjust, Patchbay controls their volume and mute over DDC/CI. See [Monitor volume and mute](displays.md#monitor-volume-and-mute).

## Hardware keys

In **Settings**, turn on **Hardware keys control the display**, then choose **Allow in System Settings** and grant Accessibility access to Patchbay. The brightness, volume and mute keys then also work on monitors that macOS cannot adjust. See [Displays](displays.md#hardware-keys) for which keys Patchbay handles.

## Bluetooth audio

Paired Bluetooth audio devices appear in the relevant priority lists when macOS reports their audio capabilities or Patchbay has seen their routes. Double-click a disconnected row, press Return with it selected, or choose **Connect** from its right-click menu. If the connection fails, hover over **Couldn't connect** to see the error. Enable **Bluetooth disconnection** in **Settings** to add **Disconnect** to the right-click menu on connected rows.

## Displays

Expand **Displays** to adjust the active MacBook screen and compatible external monitors individually. Tab to a slider and use the arrow keys, or use ⌘[ and ⌘] for the selected display. On external monitors the app uses DDC/CI directly on compatible connections.

Pick each display’s scaled (“looks like”) resolution. macOS saves the choice as it does in System Settings. See [Displays](displays.md) for how brightness, monitor volume and resolution work, and what to try when a control is missing.

<picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/displays-dark.png">
    <img src="images/displays-light.png" alt="Displays expanded with brightness sliders and resolution pickers" width="360">
</picture>

## Settings

Expand **Settings** below the device lists. Its options are grouped.

**Appearance**

- **Menu bar icon** shows the current **Output device**, or stays on the five bars with **Default**.
- **Panel opacity** sets how much the panel tints the Liquid Glass behind it. Lower values show more of the desktop, and higher values make text easier to read. With **Reduce Transparency** on in System Settings, the panel stays opaque.
- **Compact rows** reduces row spacing.

**Behaviour**

- **Open at login** starts Patchbay when you log in. If you turned it off under **System Settings → General → Login Items**, Patchbay shows a button that opens that page.
- **Auto-switch by priority** keeps the first visible, available device as the macOS default for its list. With it off, press Return to switch manually. Priority is saved by device identity, so unplugging a device preserves its place.
- **Skip built-in mic when lid is closed** dims the built-in input and skips it even when **Auto-switch by priority** is off. If the built-in mic is the default, the highest-priority eligible input takes over when one is available.
- **Bluetooth disconnection** adds **Disconnect** to the right-click menu on connected Bluetooth rows.
- **Hardware keys control the display** lets the Mac’s media keys adjust a compatible DDC monitor and requires Accessibility access. See [Hardware keys](#hardware-keys).

The **Activity alerts** switches turn the [microphone and audio output alerts](#activity-alerts) on or off.

**Updates** appears in a signed release. With **Install updates automatically** on, Patchbay checks its channel's feed a minute after launch and every six hours; with it off, it checks only when you click **Check for Updates**. When a check finds a newer build, Patchbay downloads it, checks its signature and installs it: straight away, restarting Patchbay, if the panel is closed, or otherwise when the panel next closes or Patchbay quits. **Restart to Update** installs it now. A copy Patchbay can't replace in place, such as one opened from a disk image, shows **Download** instead, and its switch reads **Check for updates automatically**. Set `PATCHBAY_DISABLE_UPDATES=1` to turn the updater off.

**Visible devices** groups devices by name. Use the microphone and speaker switches to hide inputs and outputs independently and restore them at the same priority, or click a device’s name to hide or show all of its routes at once. A hidden device remains listed while it is in use.

On a nightly build, **Settings** shows **Nightly** and the commit it was built from. To quit Patchbay, right-click the menu bar icon and choose **Quit Patchbay**.

<picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/settings-dark.png">
    <img src="images/settings-light.png" alt="Settings expanded with microphone and speaker switches beside each device name, above the keyboard shortcut reference" width="360">
</picture>

## Activity alerts

**Microphone activity** is on by default. **Audio output activity** is optional. A brief popup appears under the menu bar icon when a device starts being used. Audio alerts use the active process routes reported by CoreAudio. The app reads activity metadata without opening capture streams.

<picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/activity-dark.png">
    <img src="images/activity-light.png" alt="Microphone activity popup identifying the USB Audio Interface" width="310">
</picture>

## AirPods Stereo HFP

Set compatible AirPods as your output to see the experimental **Stereo HFP** toggle under that row. It keeps 48 kHz stereo playing while the AirPods microphone is in use, instead of the low-quality audio calls usually get. Enable the toggle and let playback pause before starting a call. See [AirPods Stereo HFP](airpods-stereo-hfp.md) for how it works and its limits.
