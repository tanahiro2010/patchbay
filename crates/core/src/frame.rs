#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Standard,
    DeviceList,
    Priority,
}

#[derive(Debug, PartialEq)]
pub enum UiEffect {
    Animate(Motion),
    Instant,
    Focus(String, bool),
    ScrollIntoView(String),
    WakeAt(f64),
    Quit,
}

#[derive(Default)]
pub struct Frame<'a> {
    pub now: f64,
    pub double_click_interval: f64,
    pub by_keys: bool,
    pub repeat: bool,
    pub focused: Option<&'a str>,
    pub pointer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Left,
    Right,
    Up,
    Down,
    Escape,
    Command(char),
    Function(u8),
    Other,
}

#[derive(Clone, Copy, Default)]
pub struct Mods {
    pub cmd: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
}

pub struct KeyInput {
    pub key: Key,
    pub mods: Mods,
}

#[derive(Default)]
pub(crate) struct Step<'a> {
    pub frame: Frame<'a>,
    pub ui: Vec<UiEffect>,
    pub effects: Vec<crate::effects::Effect>,
}
