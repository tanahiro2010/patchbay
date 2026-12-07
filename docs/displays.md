# Displays

Patchbay controls the brightness, volume and resolution of your displays from the **Displays** section of the picker, and can route the Mac’s hardware keys to monitors that macOS cannot adjust itself. This page explains how each control works and when it is available.

- [Which displays appear](#which-displays-appear)
- [Brightness](#brightness)
- [Monitor volume and mute](#monitor-volume-and-mute)
- [Resolution](#resolution)
- [Hardware keys](#hardware-keys)
- [When a control is missing](#when-a-control-is-missing)

## Which displays appear

The brightness sliders list the MacBook screen while it is active, and every external monitor that answers DDC/CI brightness requests. When you close the lid, the MacBook screen disappears from the list.

The resolution pickers list every active display. In a mirror set, only the primary display offers a resolution, because the others follow it.

Patchbay checks the displays again once a second while the picker is open, and whenever macOS reports a display change, so plugging in or waking a monitor updates the list without reopening the panel.

## Brightness

The MacBook screen uses the same brightness control as the Mac’s own brightness keys and Control Centre.

External monitors are adjusted over DDC/CI, the control channel most monitors provide alongside the picture. Patchbay ships with [m1ddc](https://github.com/waydabber/m1ddc), which sends these commands on Apple silicon Macs, so no extra software is needed. It reads each monitor’s brightness range, so the slider covers the monitor’s full range whatever its own scale.

Whether DDC/CI works depends on the monitor, the cable and anything in between. A direct DisplayPort or USB-C connection is the most reliable. Some docks, adapters and HDMI ports do not pass DDC/CI through. If a monitor turns DDC/CI off in its on-screen menu, turn it on there.

## Monitor volume and mute

Monitors with built-in speakers often appear in macOS as an output that cannot change its own volume. When such a monitor is your current output and it supports DDC/CI volume, Patchbay’s output slider adjusts the monitor’s speakers directly.

Patchbay matches the audio output to the monitor by name, so two identical monitors cannot be told apart and get no DDC volume.

Some monitors do not report their current volume until it has been set once. Patchbay then uses the last level it read or set for that monitor. With no saved level, the slider shows “—” until you choose one, and the first relative step starts from 0% so it is never loud. Patchbay remembers these levels in `ddc-audio.json` in its settings folder.

Mute appears only after the monitor has answered a mute query, because many monitors accept volume over DDC/CI but ignore mute.

## Resolution

Each display offers the scaled (“looks like”) sizes that suit it, as System Settings does. Patchbay lists the sizes that match the display’s native shape and are marked safe for the desktop. When the display supports HiDPI, only the sharp HiDPI sizes are offered, plus the native size at 1× labelled **Native**. macOS’s recommended size is labelled **Default**.

Changing size keeps the current refresh rate when the new size offers it, and otherwise uses the fastest rate available. A display that reports a variable rate shows **Variable**.

macOS saves the choice permanently, as System Settings does. If an app is in full screen or has captured the display, macOS may refuse the change. Patchbay then shows the reason and keeps the previous mode.

## Hardware keys

With **Hardware keys control the display** turned on in **Settings** and Accessibility access granted, Patchbay listens for the Mac’s brightness, volume and mute keys and acts only where macOS cannot:

- **Brightness (F1 and F2)** adjusts the external monitor under the pointer when macOS cannot dim that monitor itself. If the pointer is over a mirrored or ambiguous area, macOS handles the key.
- **Volume (F11 and F12) and mute (F10)** adjust the current output’s monitor over DDC/CI when macOS cannot change that output’s volume. Mute needs a monitor that reports its mute state.
- Each press moves one sixteenth of the range. Hold Option and Shift together for steps of one sixty-fourth.

Everything else goes to macOS unchanged: keys for outputs and displays macOS controls, keys while displays are being reconfigured, and presses with Command, Control or Option alone. If another app, such as MonitorControl, also handles the hardware keys, turn off its key handling so only one app responds.

## When a control is missing

| What you see                              | Why                                                                                     | What to try                                                                             |
| ----------------------------------------- | --------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| A monitor has no brightness slider        | It did not answer a DDC/CI brightness request                                           | Connect it directly over DisplayPort or USB-C, and turn on DDC/CI in its on-screen menu |
| No volume slider for a monitor’s speakers | The monitor does not support DDC/CI volume, or another output with the same name exists | Use the monitor’s own controls                                                          |
| No mute button                            | The monitor has not reported its mute state                                             | Change the volume once, or use the monitor’s own mute                                   |
| Hardware keys do nothing on a monitor     | Accessibility access is missing, or macOS controls that display or output               | Choose **Allow in System Settings** in **Settings**                                     |
| A resolution change is refused            | An app is in full screen or has captured the display                                    | Leave full screen and try again                                                         |
