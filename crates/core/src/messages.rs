use crate::{
    bluetooth::Request,
    media_keys::{KeyAccess, Outcome},
};
use patchbay_types::{
    display::{Display, Screen},
    modes::{ModeList, ModeTarget},
};

pub enum Msg {
    Report(Report),
    Dismiss,
    Setting(Setting),
    PreviewPanelOpacity(Option<crate::priorities::PanelOpacity>),
    SelectDevice(String),
    ToggleVisibilityFor(String),
    ToggleVisibilityGroup(String),
    CancelPendingSelection,
    CancelClick(String),
    CancelDrop,
    Mute(patchbay_types::Direction),
    Volume(patchbay_types::Direction, f32, crate::effects::VolumeGesture),
    AdjustVolume(patchbay_types::Direction, f32),
    Display(DisplayMsg),
    TrayReady,
    MediaKeysReady,
    Open(Option<patchbay_types::ClickPoint>),
    TrayClick(Option<patchbay_types::ClickPoint>),
    Key(crate::frame::KeyInput),
    ListKey(crate::frame::KeyInput),
    KeyUp(crate::frame::KeyInput),
    Modifiers(crate::frame::Mods),
    Tick(f64),
    ToggleSettings,
    ToggleVisibility,
    ToggleDisplays,
    ToggleAudio,
    AllowHardwareKeys,
    OpenLoginItemsSettings,
    Update(crate::update::UpdateEffect),
    SelectAfterClick(String),
    DoubleClick(String),
    Connect(String, bool),
    MovePriority(String, isize),
    DragPriority {
        source: String,
        target: Option<String>,
        finished: bool,
    },
}

pub enum Report {
    DevicesChanged,
    ControlsChanged,
    AirPods(Option<(u32, String)>),
    KeyAccess(KeyAccess),
    MediaKey(Outcome),
    DisplaysUpdated {
        session: u64,
        levels: Vec<(Display, f32)>,
        screens: Vec<(Screen, ModeList)>,
    },
    BrightnessWritten {
        session: u64,
        uuid: String,
        result: Result<(), String>,
    },
    ModeWritten {
        session: u64,
        uuid: String,
        name: String,
        result: Result<ModeTarget, String>,
    },
    BluetoothDone {
        address: String,
        request: Request,
        error: Option<String>,
    },
    Audio(crate::effects::AudioReport),
    Update(crate::update::UpdateNotice),
}

pub enum DisplayMsg {
    Select(String),
    Set(String, f32),
    Preview(String, f32),
    Finish {
        uuid: String,
        level: f32,
        original: f32,
        cancelled: bool,
    },
    Choose(String, patchbay_types::modes::Resolution),
}

#[derive(Clone, Copy)]
pub enum Setting {
    OpenAtLogin(bool),
    AutoUpdate,
    Automatic,
    CompactRows,
    InputAlert,
    OutputAlert,
    BluetoothDisconnection,
    SkipClosedLidMic,
    HardwareKeys,
    StereoHfp,
    Shortcuts,
    MenuBarIcon(crate::priorities::MenuBarIcon),
    PanelOpacity(crate::priorities::PanelOpacity),
}
