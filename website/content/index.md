---
title: Device Switcher
description: A keyboard-first macOS menu bar app for switching audio devices and seeing which hardware is actually in use.
repository: https://github.com/x-ryoppippi/device-switcher
hero:
  eyebrow: Device Switcher for macOS
  heading: Pick the right mic. See which one is live.
  lede: A keyboard-first menu bar app for switching audio devices and seeing which hardware is actually in use. Built in Rust on CoreAudio.
  requirements:
    - Apple silicon
    - macOS 26 or later
    - Private repository access
features:
  - id: priority
    title: Priority ordering
    details: Rank microphones and outputs in separate lists by dragging a row or pressing ⌘J and ⌘K. Turn on Auto-switch by priority and the first available device in each list takes over. An unplugged device keeps its place. The Skip built-in mic when lid is closed setting dims and skips the built-in mic even when Auto-switch is off.
    crops:
      - image: picker
        y: 462
        height: 296
        alt: The output list with AirPods Pro first and current, then MacBook Pro Speakers and Studio Display.
  - id: activity
    title: Active microphone indicators
    details: A brief popup under the menu bar icon names the device the moment it starts being used. Microphone alerts are on by default and output alerts are optional. Activity comes from CoreAudio metadata, without opening a capture stream.
    image:
      src: activity.png
      width: 620
      height: 114
      alt: A popup reading “Microphone in use, USB Audio Interface”.
  - id: sliders
    title: Separate input and output sliders
    details: Each slider follows the current macOS default and names the device it controls. Enable hardware key control and grant Accessibility access to adjust volume, mute and brightness on compatible DDC monitors with the Mac’s media keys.
    crops:
      - image: picker
        y: 336
        height: 106
        alt: The input slider for MacBook Pro Microphone at 65%.
      - image: picker
        y: 768
        height: 106
        alt: The output slider for AirPods Pro at 65%.
  - id: mute
    title: Mute
    details: Press ⌘M to mute or unmute the current output. Volume and mute appear whenever the device provides writable controls.
    crops:
      - image: picker
        y: 1132
        height: 120
        alt: The shortcut hints at the foot of the picker, including ⌘M for mute and ⌘− and ⌘= for volume.
  - id: stereo-hfp
    title: AirPods Stereo HFP
    badge: Experimental
    details: Select an AirPods output to reveal the toggle, enable it and let playback pause before a call. The panel reports 48 kHz Stereo HFP once the profile and sample rate are verified. Off by default; availability depends on model, firmware and macOS Bluetooth state.
    crops:
      - image: picker
        y: 872
        height: 170
        alt: The AirPods Pro card with its Stereo HFP toggle switched off.
shortcuts:
  - keys: [["↑"], ["↓"]]
    action: Move through the device list
  - keys: [["←"], ["→"]]
    action: Jump to outputs or inputs
  - keys: [["Return"]]
    action: Set the selected device as the macOS default when automatic switching is off
  - keys: [["⌘", "K"], ["⌘", "J"], ["⌘", "↑"], ["⌘", "↓"]]
    action: Move the selected device up or down in its priority list
  - keys: [["⌘", "−"], ["⌘", "="]]
    action: Lower or raise the current output level by 5%
  - keys: [["⌘", "M"]]
    action: Toggle the current output mute
  - keys: [["⌘", ","]]
    action: Expand or collapse Settings
  - keys: [["Esc"]]
    action: Close Settings or dismiss the picker
---

## Install

Download the signed and notarised DMG or ZIP from the [nightly prerelease](https://github.com/x-ryoppippi/device-switcher/releases/tag/nightly). You need an Apple silicon Mac running macOS 26 or later and GitHub access to the private repository.

Move the app to Applications and click the menu bar icon to open the picker. For an unsigned fallback, download **Device-Switcher-macos-arm64** from a successful main-branch [CI run](https://github.com/x-ryoppippi/device-switcher/actions/workflows/ci.yml).

## Displays and Bluetooth

Expand **Displays** to pick a scaled resolution for each active screen and adjust brightness on the MacBook display and compatible external monitors. Use the arrow keys on a focused slider, or press ⌘[ and ⌘] to adjust brightness on the selected display.

Paired Bluetooth audio devices can stay in their priority lists when disconnected. Use **Connect**, double-click a dimmed device, or press Return to reconnect. To disconnect from the picker, enable **Bluetooth disconnection** in Settings and choose **Disconnect** from a connected device’s right-click menu.

## Credits

[AudioPriorityBar](https://github.com/tobi/AudioPriorityBar) inspired device priorities and automatic switching. [Airband](https://tangled.org/kaeden.codes/airband) inspired the AirPods Stereo HFP feature and documents the Bluetooth audio selector it uses.
