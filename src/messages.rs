use device_switcher_core::{
    bluetooth::Request,
    media_keys::{KeyAccess, Outcome},
};
use device_switcher_types::{
    display::{Display, Screen},
    modes::{ModeList, ModeTarget},
};
use rune::AppHandle;

use crate::picker::Picker;

pub enum Msg {
    Report(Report),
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

pub trait ReportSink {
    fn report(&self, report: Report);
}

impl ReportSink for AppHandle<Picker> {
    fn report(&self, report: Report) {
        self.update_if(move |picker, tx| crate::ui::send(picker, tx, Msg::Report(report)));
    }
}
