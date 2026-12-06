use device_switcher_core::bluetooth::Request;
use device_switcher_core::{priorities::Priorities, tray::TrayGlyph};
use device_switcher_types::{BluetoothDevice, ClickPoint, Device, Direction};

pub enum Effect<'a> {
    SelectDefault(&'a Device),
    Bluetooth {
        address: String,
        request: Request,
        now: f64,
    },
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
    pub connection_due: Option<(String, Request, f64)>,
}

pub trait Probe {
    fn devices(&self) -> Result<Vec<Device>, String>;
    fn paired_devices(&self) -> Result<Vec<BluetoothDevice>, String>;
    fn lid_is_closed(&self) -> bool;
    fn default_device_id(&self, direction: Direction) -> Option<u32>;
}
