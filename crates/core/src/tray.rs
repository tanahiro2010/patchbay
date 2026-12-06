use crate::{TITLE, device_kind::DeviceKind, priorities::MenuBarIcon};
use device_switcher_types::Device;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayGlyph {
    Mark,
    Kind(DeviceKind),
}

pub fn tray_glyph(mode: MenuBarIcon, output: Option<&Device>) -> TrayGlyph {
    match (mode, output) {
        (MenuBarIcon::Output, Some(device)) => TrayGlyph::Kind(DeviceKind::of(device)),
        _ => TrayGlyph::Mark,
    }
}

pub fn tray_label(output: Option<&Device>) -> String {
    output.map_or_else(
        || TITLE.into(),
        |device| format!("{} — {}", TITLE, device.name),
    )
}
