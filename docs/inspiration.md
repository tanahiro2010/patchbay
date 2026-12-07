# Inspiration

## Why Patchbay

Patchbay started from a wish to have device priorities and automatic switching as free, open-source software that anyone can read, build and improve, signed and notarised so it opens like any other Mac app.

It grew out of running [AudioPriorityBar](https://github.com/tobi/AudioPriorityBar) and [BetterDisplay](https://github.com/waydabber/BetterDisplay) side by side, one for audio devices and one for displays, and wanting both in a single place. It also brings together other jobs that used to take several menu bar apps. Audio priorities, Bluetooth connections, display volume, brightness and resolution, and microphone activity alerts all live in one panel, with one set of keyboard shortcuts and one place to change settings.

## Projects it builds on

- [AudioPriorityBar](https://github.com/tobi/AudioPriorityBar) introduced the idea of ranking devices and letting the first available one become the default. Patchbay's priority lists and automatic switching follow that model.
- [Airband](https://tangled.org/kaeden.codes/airband) documented the Bluetooth audio selector behind the AirPods Stereo HFP feature.
- [BetterDisplay](https://github.com/waydabber/BetterDisplay) showed how much a Mac can do with external displays, from DDC brightness and volume to HiDPI scaled resolutions. Patchbay's display controls grew out of using it.
- [MonitorControl](https://github.com/MonitorControl/MonitorControl) was a daily tool for years and showed that the Mac's own brightness and volume keys can drive external monitors over DDC/CI. Patchbay's hardware key handling follows that idea.
- [m1ddc](https://github.com/waydabber/m1ddc) provides direct DDC/CI control for external displays and ships inside Patchbay.
- [Rune](https://github.com/anomalyco/rune) draws the picker and the menu bar icon.
