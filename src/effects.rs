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
    fn native_controls(&self, device: &Device) -> device_switcher_types::Controls;
    fn devices(&self) -> Result<Vec<Device>, String>;
    fn paired_devices(&self) -> Result<Vec<BluetoothDevice>, String>;
    fn lid_is_closed(&self) -> bool;
    fn default_device_id(&self, direction: Direction) -> Option<u32>;
}

use device_switcher_types::{Control, Controls};
use std::sync::{Arc, atomic::AtomicBool};

#[derive(Clone, Copy)]
pub enum ExternalWrite {
    Volume {
        value: f32,
        original: Control<f32>,
    },
    Mute {
        muted: bool,
        original: Control<bool>,
    },
}

pub enum AudioReport {
    ExternalControls {
        identity: (u32, String),
        native: Controls,
        controls: Controls,
        cancelled: Arc<AtomicBool>,
        volume_revision: u64,
        mute_revision: u64,
    },
    PollStopped {
        identity: (u32, String),
        cancelled: Arc<AtomicBool>,
    },
    ControlWritten {
        identity: (u32, String),
        request: ExternalWrite,
        result: Result<(), String>,
    },
}

pub enum VolumeGesture {
    Set,
    Drag,
    Finish,
}

pub enum AudioEffect {
    Watch {
        devices: [Option<Device>; 2],
        shown: bool,
    },
    Open,
    Close,
    SetVolume(Direction, f32, VolumeGesture),
    ToggleMute(Direction),
    FixtureControls(Direction, Controls),
    Report(AudioReport),
    HardwareVolume {
        device: u32,
        uid: String,
        volume: Option<f32>,
        muted: Option<bool>,
    },
}

pub struct AudioReply {
    pub controls: [Controls; 2],
    pub problem: Option<Option<String>>,
    pub changed: bool,
}
