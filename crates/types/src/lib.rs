pub mod airpods;
mod bluetooth;
pub mod display;
pub mod modes;
pub use bluetooth::{BluetoothDevice, address_from_audio_uid, canonical_address};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Direction {
    Output,
    Input,
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Output => "Output",
            Self::Input => "Input",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Device {
    pub id: u32,
    pub uid: String,
    pub name: String,
    pub direction: Direction,
    pub active: bool,
    pub available: bool,
    pub can_be_default: bool,
    pub bluetooth: bool,
    pub built_in: bool,
    pub supports_stereo_hfp: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveRoute {
    pub id: u32,
    pub name: String,
    pub direction: Direction,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Control<T> {
    #[default]
    Unavailable,
    Unknown,
    Known(T),
}

impl<T> Control<T> {
    pub fn available(value: Option<T>) -> Self {
        value.map_or(Self::Unknown, Self::Known)
    }

    pub fn is_available(&self) -> bool {
        !matches!(self, Self::Unavailable)
    }

    pub fn value(self) -> Option<T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Unknown | Self::Unavailable => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    pub volume: Control<f32>,
    pub muted: Control<bool>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClickPoint {
    pub x: f64,
    pub y: f64,
}
