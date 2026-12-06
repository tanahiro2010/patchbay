use device_switcher_audio::device_is_current;
use device_switcher_display as display;
use device_switcher_types::{Controls, Device, Direction, display::Display};

pub fn set_volume(device: &Device, value: f32) -> Result<(), String> {
    device_switcher_audio::set_volume(device, value, || {
        display::set_volume(&monitor_for_audio(device)?, value)
    })
}

pub fn set_muted(device: &Device, muted: bool) -> Result<(), String> {
    device_switcher_audio::set_muted(device, muted, || {
        display::set_muted(&monitor_for_audio(device)?, muted)
    })
}

pub fn external_controls(device: &Device) -> Option<Controls> {
    if device.direction != Direction::Output || !device_is_current(device) {
        return None;
    }
    let display = monitor_for_audio(device).ok()?;
    let volume = display::volume(&display);
    let muted = display::muted(&display);
    (volume.is_available() || muted.is_available()).then_some(Controls { volume, muted })
}

pub fn monitor_for_audio(device: &Device) -> Result<Display, String> {
    display::display_for_audio(&device.name).ok_or_else(|| {
        format!(
            "Could not resolve {} to a controllable display",
            device.name
        )
    })
}
