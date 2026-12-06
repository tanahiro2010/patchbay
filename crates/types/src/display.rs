pub const BUILTIN_PREFIX: &str = "builtin:";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Display {
    pub uuid: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub id: u32,
    pub uuid: String,
    pub name: String,
    pub builtin: bool,
}

impl Screen {
    pub fn owns(&self, display: &Display) -> bool {
        self.uuid.eq_ignore_ascii_case(&display.uuid)
            || display.uuid == format!("{BUILTIN_PREFIX}{}", self.id)
    }
}
