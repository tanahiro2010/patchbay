use crate::bluetooth::Request;
use crate::{priorities::Priorities, tray::TrayGlyph};
use patchbay_types::{BluetoothDevice, ClickPoint, Device, Direction};

pub(crate) enum Effect {
    System(SystemEffect<'static>),
    Audio(AudioEffect),
    Display(crate::displays::DisplayEffect),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginItemStatus {
    NotRegistered,
    Enabled,
    RequiresApproval,
}

pub enum SystemEffect<'a> {
    SetOpenAtLogin(bool),
    OpenLoginItemsSettings,
    SelectDefault(&'a Device),
    Bluetooth {
        address: String,
        request: Request,
        now: f64,
    },
    MediaKeys(MediaKeys),
    Window(Window),
    SetTray(TrayGlyph, String),
    SetAlerts(u8),
    SetPanelOpacity(crate::priorities::PanelOpacity),
    SavePriorities(&'a Priorities),
    Update(crate::update::UpdateEffect),
}

#[derive(Clone, Copy)]
pub enum Window {
    Open(Option<ClickPoint>),
    Reposition,
    Hide,
}

#[derive(Default)]
pub struct Receipt {
    pub access: Option<crate::media_keys::KeyAccess>,
    pub(crate) wake: Option<f64>,
    pub height: Option<f32>,
    pub close_after_selection: bool,
}

pub trait Probe {
    fn login_item_status(&self) -> LoginItemStatus;
    fn native_controls(&self, device: &Device) -> patchbay_types::Controls;
    fn devices(&self) -> Option<Result<Vec<Device>, String>>;
    fn paired_devices(&self) -> Option<Vec<BluetoothDevice>>;
    fn lid_is_closed(&self) -> Option<bool>;
    fn default_device_id(&self, direction: Direction) -> Option<u32>;
    fn updates(&self) -> Option<crate::update::Updates> {
        None
    }
}

use patchbay_types::{Control, Controls};
use std::sync::{Arc, atomic::AtomicBool};

#[derive(Clone, Copy)]
pub enum ExternalWrite {
    Volume { value: f32, original: Control<f32> },
    Mute { muted: bool, original: Control<bool> },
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

pub enum MediaKeys {
    SetWanted { on: bool, prompt: bool },
    Allow(f64),
    Recheck,
}

pub trait Platform: Probe {
    fn perform(&mut self, effect: SystemEffect<'_>) -> Result<Receipt, String>;
    fn audio_effect(&mut self, effect: AudioEffect) -> AudioReply;
    fn display_effect(
        &mut self,
        effect: crate::displays::DisplayEffect,
    ) -> Result<(), crate::displays::Write>;
    fn preferences(&self) -> &crate::priorities::PriorityFile;
    fn poll_access(&mut self, _now: f64) -> Option<crate::media_keys::KeyAccess> {
        None
    }
    fn poll_devices(&mut self, _now: f64, _current: &[Device]) -> Option<Vec<Device>> {
        None
    }
    fn scripted_key(
        &mut self,
        _event: &crate::frame::KeyInput,
        _phase: crate::media_keys::policy::Phase,
        _model: &crate::picker::Model,
    ) -> Option<ScriptAction> {
        None
    }
    fn has_media_keys(&self) -> bool {
        false
    }
}

pub enum ScriptAction {
    Handled(bool),
    Outcome(crate::media_keys::Outcome),
    Devices(Vec<Device>),
    ToggleLid,
    ToggleCommand,
    TrayClick,
}
