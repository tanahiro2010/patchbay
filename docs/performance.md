# Keeping the picker responsive

Device Switcher puts display control, Bluetooth connection changes and hardware-key
actions on workers so they can finish independently of input and rendering. Some
audio discovery and native controls still run on the UI thread.
This comparison follows the source paths in Device Switcher and AudioPriorityBar's
[reviewed main revision](https://github.com/tobi/AudioPriorityBar/tree/ffb762a82f7f7e1b294dc9b18a8454149dec890a).
A latency comparison would require profiling both apps on the same hardware.

## AudioPriorityBar's refresh path

AudioPriorityBar supplies one `@MainActor` `AudioManager` with 16 `@Published`
properties to its SwiftUI `MenuBarExtra` in `.window` style. The panel root observes
that object and builds the device sections. The volume slider and device rows observe
it too. A volume or mute publication can invalidate those observers, including the
panel root. SwiftUI can still reconcile the resulting views by identity, and the
device list provides explicit row IDs. The publication tells us which views can be
invalidated. Frame layout and drawing costs would require measurement.
[App and model](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/AudioPriorityBarApp.swift#L4-L16),
[published fields](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/AudioPriorityBarApp.swift#L72-L89),
[panel](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/Views/MenuBarView.swift#L5-L80),
[volume slider](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/Views/MenuBarView.swift#L205-L219),
[list and row](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/Views/DeviceListView.swift#L22-L86).

The service registers the same listener block on `DispatchQueue.main` for the
device list, default input and default output. The block schedules a `Task { @MainActor in … }`
through the manager's callback and synchronously replaces the per-device mute and
volume registrations on the main queue. The task calls `refreshDevices()`, which
enumerates device IDs, probes each for input and output streams, reads metadata for
the matching directions and rebuilds the published lists. Each delivered callback
takes the same path, so a route change that produces several callbacks can repeat
the work. A slow synchronous CoreAudio call can delay UI handling while it runs.
[System listeners](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/Services/AudioDeviceService.swift#L231-L277),
[registration replacement](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/Services/AudioDeviceService.swift#L280-L385),
[main-actor handler](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/AudioPriorityBarApp.swift#L412-L435),
[list refresh](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/AudioPriorityBarApp.swift#L189-L245),
[enumeration](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/Services/AudioDeviceService.swift#L13-L57),
[device probes](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/Services/AudioDeviceService.swift#L435-L465).

Mute and volume notifications have their own main-queue block. They schedule a
main-actor refresh of mute status and output volume. Edit mode, visibility and
category changes call `refreshDevices()` directly. Reordering moves the existing
array in memory, and speaker/headphone and custom mode changes update mode and
may apply priorities. Those paths can still lead to a later full refresh if they
change a default device and CoreAudio delivers a notification.
[Control refresh](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/AudioPriorityBarApp.swift#L100-L131),
[control callback](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/AudioPriorityBarApp.swift#L176-L187),
[settings handlers](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/AudioPriorityBarApp.swift#L247-L325),
[reordering and route writes](https://github.com/tobi/AudioPriorityBar/blob/ffb762a82f7f7e1b294dc9b18a8454149dec890a/AudioPriorityBar/AudioPriorityBarApp.swift#L353-L410).

## Device Switcher's UI and workers

The picker view builds Rune elements from picker state. Rune lays out and paints
on the UI thread, uses retained state to advance animations without rerunning the
view, and normally uses instanced GPU drawing with Metal on macOS. Worker results
reach the UI through `AppHandle`. An `update_if` closure runs on the UI thread and
reports whether it changed state the view reads. Returning `false` avoids a view
commit and redraw from that update alone. `update` always marks state dirty.
[Picker view](../crates/ui/src/view.rs#L1719),
[Rune dependency](../Cargo.toml#L10),
[Rune frame model](https://github.com/anomalyco/rune/blob/9d01cca8194c3d052bb04d4c7ef629382870223d/ARCHITECTURE.md#L59-L81),
[Metal and instancing](https://github.com/anomalyco/rune/blob/9d01cca8194c3d052bb04d4c7ef629382870223d/ARCHITECTURE.md#L124-L134),
[update contract](https://github.com/anomalyco/rune/blob/9d01cca8194c3d052bb04d4c7ef629382870223d/crates/rune/src/app/handle.rs#L133-L148).

- **Displays and DDC.** The display panel worker enumerates displays and modes,
  reads brightness, and takes requests for brightness writes and CoreGraphics
  resolution changes. The external audio poller and writer handle DDC volume
  and mute. The display crate runs the packaged `m1ddc` helper synchronously,
  one command at a time. Display refreshes send snapshots for the picker to
  compare. Brightness and mode write completions request a view update.
  [Display worker](../src/display_worker.rs#L10),
  [screen comparison](../crates/core/src/displays.rs#L249),
  [external audio workers](../src/audio_worker.rs#L45),
  [DDC subprocess](../crates/display/src/lib.rs#L512),
  [CoreGraphics configuration](../crates/display/src/lib.rs#L1000).
- **Bluetooth, audio activity and hardware keys.** IOBluetooth connect and
  disconnect calls run on a worker. The audio activity monitor samples process
  routes in the background and posts popups on activity changes. The hardware
  key tap has its own run loop. It uses cached routing information and a bounded
  queue to hand requests to a worker that batches actions, performs display I/O
  and reports outcomes to the picker.
  [Bluetooth worker](../src/audio_worker.rs#L21),
  [IOBluetooth calls](../crates/audio/src/bluetooth.rs#L85),
  [activity monitor](../src/activity_monitor.rs#L46),
  [tap thread](../src/media_keys/tap.rs#L109),
  [tap dispatch](../src/media_keys/tap.rs#L253),
  [media-key worker](../src/media_keys/mod.rs#L245),
  [batch and result handling](../src/media_keys/mod.rs#L393).
- **Audio discovery and native controls.** System audio and lid notifications
  share a flag that allows one pending picker refresh. The closure still
  enumerates CoreAudio devices and reads paired Bluetooth devices on the UI
  thread. It compares the resulting state after doing that work. Opening the
  picker also refreshes synchronously. Native controls watch the current input
  and output while the picker is open, and each control-change report requests
  a view update. Native control reads, volume and mute writes, and route selection still
  have synchronous UI paths. The write helpers can also fall back to DDC if
  the output's native control is unavailable when the write runs.
  [Notification coalescing](../src/main.rs#L233),
  [picker refresh](../crates/core/src/picker.rs#L457),
  [audio enumeration](../crates/audio/src/lib.rs#L293),
  [opening the picker](../crates/core/src/picker.rs#L681),
  [route selection](../crates/core/src/picker.rs#L1250),
  [native control watchers](../src/platform/audio_worker.rs#L224),
  [picker writes](../src/platform/audio_worker.rs#L327),
  [write fallbacks](../src/audio.rs#L5).

Rust checks which values can move between threads (`Send`) and which can be
shared by reference (`Sync`). Rune requires `Send` for queued closures and
keeps mutable picker state on the UI thread. The audio watcher requires both
traits for its callback, which it stores in a registry protected by a mutex. The
CoreAudio callback and other native interfaces still rely on correct unsafe code
and OS API contracts.
[Rust's concurrency traits](https://doc.rust-lang.org/nomicon/send-and-sync.html),
[Rune's closure bounds](https://github.com/anomalyco/rune/blob/9d01cca8194c3d052bb04d4c7ef629382870223d/crates/rune/src/app/handle.rs#L133-L148),
[audio callback registration](../crates/audio/src/lib.rs#L256),
[CoreAudio callback](../crates/audio/src/lib.rs#L870).

## The same design in Swift

A Swift app can pre-create and reuse an AppKit `NSPanel`, monitor CoreAudio and
perform blocking reads on a dedicated background queue, and deliver changed
values as `Sendable` data to narrowly scoped `@MainActor` view state. That gives
it the same separation between hardware latency and UI updates. A
`MenuBarExtra` and an environment object make a shared observable model easy to
wire up. Rune's worker-facing handle makes the transfer back to the UI explicit.
Both approaches leave queue placement and invalidation scope to the app. Swift 6
language mode checks actor isolation and `Sendable` at compile time, narrowing
the gap in compiler support for data-race safety.
[AppKit panel](https://developer.apple.com/documentation/appkit/nspanel),
[SwiftUI model observation](https://developer.apple.com/documentation/swiftui/monitoring-model-data-changes-in-your-app),
[Swift 6 concurrency checking](https://www.swift.org/migration/documentation/swift-6-concurrency-migration-guide/enabledataracesafety/).

## Contributor rules

- Keep hardware I/O on workers, including CoreAudio enumeration and writes,
  IOBluetooth queries and connection changes, DDC commands and CoreGraphics
  display configuration. Treat the current synchronous picker paths as work
  to move off the UI thread. Keep window placement and view mutations on the UI loop.
- Send changed values when practical. When a worker returns a snapshot, compare
  it with current state in `update_if` and return `true` only when state the view
  reads has changed. Use cached topology for reorder and visibility changes.
- Keep listener callbacks short. Coalesce bursts before doing hardware work,
  refresh the affected properties, and update listener registrations when the
  watched devices or properties change.
- Carry device identity and a session or revision with delayed results. Check
  them before applying the result, and preserve newer slider or route choices.
  Keep at most one brightness write in flight per display and retain the latest
  pending level while it completes.
