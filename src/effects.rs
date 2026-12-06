use device_switcher_core::{priorities::Priorities, tray::TrayGlyph};
use device_switcher_types::ClickPoint;

pub enum Effect<'a> {
    Window(Window),
    SetTray(TrayGlyph, String),
    SetAlerts(u8),
    SavePriorities(&'a Priorities),
}

#[derive(Clone, Copy)]
pub enum Window {
    Open(Option<ClickPoint>),
    Reposition,
    Hide,
}

#[derive(Default)]
pub struct Receipt {
    pub height: Option<f32>,
}
