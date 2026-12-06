use crate::{
    bluetooth::Request,
    media_keys::{KeyAccess, Outcome},
};
use device_switcher_types::{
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
    CancelPendingSelection,
    CancelClick(String),
    CancelDrop,
    Mute(device_switcher_types::Direction),
    Volume(
        device_switcher_types::Direction,
        f32,
        crate::effects::VolumeGesture,
    ),
    AdjustVolume(device_switcher_types::Direction, f32),
    Display(DisplayMsg),
    TrayReady,
    MediaKeysReady,
    Open(Option<device_switcher_types::ClickPoint>),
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
    Choose(String, device_switcher_types::modes::Resolution),
}

#[derive(Clone, Copy)]
pub enum Setting {
    Automatic,
    CompactRows,
    InputAlert,
    OutputAlert,
    BluetoothDisconnection,
    SkipClosedLidMic,
    HardwareKeys,
    StereoHfp,
    Shortcuts,
    LargerText(bool),
    MenuBarIcon(crate::priorities::MenuBarIcon),
    PanelOpacity(crate::priorities::PanelOpacity),
}
