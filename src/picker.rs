use std::sync::{
    Arc, Weak,
    atomic::{AtomicU8, Ordering},
};

use rune::{AppHandle, Key, KeyEvent, Shortcut, ShortcutId, TextEdit, Tray, Tx};

use crate::activity::{CAMERA_ALERT, MIC_ALERT, OUTPUT_ALERT, STEREO_HFP};
use crate::audio::{self, Device, Direction};
use crate::priorities::Priorities;

pub const WIDTH: f32 = 660.0;
pub const SHORTCUT_CONTROL: &str = "record-shortcut";

pub struct Picker {
    handle: Option<AppHandle<Self>>,
    tray: Weak<Tray>,
    shortcut_id: Option<ShortcutId>,
    pub recording_shortcut: bool,
    devices: Vec<Device>,
    pub query: TextEdit,
    pub selected: usize,
    pub priorities: Priorities,
    pub problem: Option<String>,
    pub shortcut_problem: Option<String>,
    pub airpods_status: Option<String>,
    pub controls: audio::Controls,
    pub settings_open: bool,
    alerts: Arc<AtomicU8>,
    shown: bool,
    initialised: bool,
}

impl Picker {
    pub fn new(handle: AppHandle<Self>, alerts: Arc<AtomicU8>) -> Self {
        let (priorities, problem) = match Priorities::load() {
            Ok(priorities) => (priorities, None),
            Err(problem) => (Priorities::default(), Some(problem)),
        };
        let mut picker = Self {
            handle: Some(handle),
            priorities,
            alerts,
            ..Self::empty()
        };
        picker.refresh(true);
        picker.publish_alerts();
        if problem.is_some() {
            picker.problem = problem;
        }
        picker
    }

    fn empty() -> Self {
        Self {
            handle: None,
            tray: Weak::new(),
            shortcut_id: None,
            recording_shortcut: false,
            devices: Vec::new(),
            query: TextEdit::new(""),
            selected: 0,
            priorities: Priorities::default(),
            problem: None,
            shortcut_problem: None,
            airpods_status: None,
            controls: audio::Controls {
                volume: None,
                muted: None,
            },
            settings_open: false,
            alerts: Arc::default(),
            shown: false,
            initialised: false,
        }
    }

    pub fn preview() -> Self {
        let mut picker = Self {
            devices: [
                ("AirPods Pro", Direction::Output, true),
                ("MacBook Pro Speakers", Direction::Output, false),
                ("Studio Display", Direction::Output, false),
                ("MacBook Pro Microphone", Direction::Input, true),
                ("USB Audio Interface", Direction::Input, false),
            ]
            .into_iter()
            .enumerate()
            .map(|(index, (name, direction, active))| Device {
                id: index as u32,
                uid: name.to_owned(),
                name: name.to_owned(),
                direction,
                active,
            })
            .collect(),
            ..Self::empty()
        };
        picker.query.focused = true;
        picker.update_controls();
        picker
    }

    pub fn results(&self) -> Vec<&Device> {
        let query = self.query.text.to_lowercase();
        self.devices
            .iter()
            .filter(|device| {
                let search = format!(
                    "{} {}",
                    device.name.to_lowercase(),
                    device.direction.label().to_lowercase()
                );
                query.split_whitespace().all(|word| search.contains(word))
            })
            .collect()
    }

    pub fn refresh(&mut self, apply_automatic: bool) {
        let selected = self
            .results()
            .get(self.selected)
            .map(|device| (device.uid.clone(), device.direction));
        let mut devices = match audio::devices() {
            Ok(devices) => devices,
            Err(error) => {
                self.problem = Some(error);
                return;
            }
        };
        self.priorities.sort(&mut devices);

        if apply_automatic && self.priorities.automatic {
            for direction in [Direction::Output, Direction::Input] {
                if self.initialised && same_devices(&self.devices, &devices, direction) {
                    continue;
                }
                let Some(device) = self.priorities.preferred(&devices, direction) else {
                    continue;
                };
                if device.active {
                    continue;
                }
                match audio::select(device) {
                    Ok(()) => {
                        let id = device.id;
                        for device in devices
                            .iter_mut()
                            .filter(|device| device.direction == direction)
                        {
                            device.active = device.id == id;
                        }
                    }
                    Err(error) => self.problem = Some(error),
                }
            }
        }
        self.initialised = true;
        self.devices = devices;
        self.reselect(
            selected
                .as_ref()
                .map(|(uid, direction)| (uid.as_str(), *direction)),
        );
    }

    fn reselect(&mut self, selected: Option<(&str, Direction)>) {
        let results = self.results();
        self.selected = selected
            .and_then(|(uid, direction)| {
                results
                    .iter()
                    .position(|device| device.uid == uid && device.direction == direction)
            })
            .unwrap_or_else(|| self.selected.min(results.len().saturating_sub(1)));
        self.update_controls();
    }

    pub fn open(&mut self, tx: &mut Tx) {
        self.open_at(tx, None);
    }

    pub fn open_at(&mut self, tx: &mut Tx, click: Option<crate::tray_anchor::ClickPoint>) {
        self.problem = None;
        if self.handle.is_some() {
            self.refresh(true);
        }
        self.query = TextEdit::new("");
        self.query.focused = true;
        self.selected = self
            .devices
            .iter()
            .position(|device| device.direction == Direction::Output && device.active)
            .unwrap_or(0);
        self.shown = true;
        tx.focus("device-search", false);
        self.reveal_selected(tx);
        self.update_controls();
        if let Some(handle) = &self.handle {
            crate::tray_anchor::place(handle, self.tray.upgrade().as_deref(), WIDTH, click);
            handle.open();
        }
    }

    pub fn toggle(&mut self, tx: &mut Tx) {
        if self.recording_shortcut {
            self.recording_shortcut = false;
        } else if self.shown {
            self.dismiss();
        } else {
            self.open(tx);
        }
    }

    pub fn dismiss(&mut self) {
        self.shown = false;
        self.recording_shortcut = false;
        self.settings_open = false;
        if let Some(handle) = &self.handle {
            handle.hide();
        }
    }

    pub fn edited(&mut self, tx: &mut Tx) {
        self.selected = 0;
        self.reveal_selected(tx);
        self.update_controls();
    }

    fn move_selection(&mut self, delta: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.results().len().saturating_sub(1));
        self.update_controls();
    }

    fn reveal_selected(&self, tx: &mut Tx) {
        if let Some(device) = self.results().get(self.selected) {
            tx.scroll_into_view_in(list_key(device.direction), device_key(device));
        }
    }

    fn select_direction(&mut self, direction: Direction) {
        if let Some(index) = self
            .results()
            .iter()
            .position(|device| device.direction == direction)
        {
            self.selected = index;
            self.update_controls();
        }
    }

    pub fn rank(&self, selected: &Device) -> usize {
        self.devices
            .iter()
            .filter(|device| device.direction == selected.direction)
            .position(|device| device.uid == selected.uid)
            .unwrap_or(0)
            + 1
    }

    pub fn reorder(&mut self, delta: isize) {
        let results = self.results();
        let Some(left) = results.get(self.selected) else {
            return;
        };
        let next = if delta < 0 {
            self.selected
                .checked_sub(1)
                .and_then(|index| results.get(index))
        } else {
            results.get(self.selected + 1)
        };
        let Some(right) = next.filter(|right| right.direction == left.direction) else {
            return;
        };
        let (uid, direction) = (left.uid.clone(), left.direction);
        let mut priorities = self.priorities.clone();
        priorities.exchange(&self.devices, left, right);
        if self.save(priorities) {
            self.priorities.sort(&mut self.devices);
            self.reselect(Some((&uid, direction)));
        }
    }

    pub fn toggle_automatic(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.automatic = !priorities.automatic;
        self.save(priorities);
    }

    pub fn toggle_settings(&mut self, tx: &mut Tx) {
        self.settings_open = !self.settings_open;
        self.recording_shortcut = false;
        tx.animated();
        tx.focus("settings", tx.by_keys());
    }

    pub fn connect_tray(&mut self, tray: Weak<Tray>) {
        self.tray = tray;
        if let Some(handle) = &self.handle {
            match self
                .priorities
                .shortcut
                .parse::<Shortcut>()
                .and_then(|shortcut| handle.register_shortcut(shortcut, Self::toggle))
            {
                Ok(id) => self.shortcut_id = Some(id),
                Err(error) => {
                    self.shortcut_problem = Some(format!("Global shortcut unavailable ({error})"));
                }
            }
        }
        self.update_tray_tooltip();
    }

    pub fn shortcut_label(&self) -> String {
        self.priorities.shortcut.parse::<Shortcut>().map_or_else(
            |_| self.priorities.shortcut.clone(),
            |shortcut| shortcut.keycaps().join(""),
        )
    }

    fn update_tray_tooltip(&self) {
        if let Some(tray) = self.tray.upgrade() {
            let tooltip = match self.shortcut_id {
                Some(_) => format!("{} ({})", crate::TITLE, self.shortcut_label()),
                None => crate::TITLE.to_owned(),
            };
            tray.set_tooltip(tooltip);
        }
    }

    pub fn begin_recording_shortcut(&mut self, tx: &mut Tx) {
        self.recording_shortcut = true;
        tx.focus(SHORTCUT_CONTROL, true);
    }

    pub fn record_shortcut(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if !self.recording_shortcut {
            return false;
        }
        if event.key == Key::Escape
            && !event.mods.cmd
            && !event.mods.ctrl
            && !event.mods.alt
            && !event.mods.shift
            && !event.mods.logo
        {
            self.recording_shortcut = false;
        } else if !tx.key_repeat()
            && let Some(key) = tx.physical_key()
        {
            let shortcut = Shortcut::from_physical_key(key, event.mods)
                .and_then(|shortcut| shortcut.require_modifier().map(|()| shortcut));
            match shortcut {
                Ok(shortcut) => self.change_shortcut(shortcut),
                Err(error) => {
                    self.shortcut_problem = Some(format!("Could not use shortcut ({error})"))
                }
            }
        }
        true
    }

    fn change_shortcut(&mut self, shortcut: Shortcut) {
        let chord = shortcut.to_string();
        if self.shortcut_id.is_some() && self.priorities.shortcut == chord {
            self.recording_shortcut = false;
            return;
        }
        let handle = self.handle.clone();
        let next = match &handle {
            Some(handle) => match handle.register_shortcut(shortcut, Self::toggle) {
                Ok(id) => Some(id),
                Err(error) => {
                    self.shortcut_problem = Some(format!("Could not use shortcut ({error})"));
                    return;
                }
            },
            None => None,
        };
        let mut priorities = self.priorities.clone();
        priorities.shortcut = chord;
        if !self.save(priorities) {
            if let (Some(handle), Some(next)) = (&handle, next) {
                let _ = handle.unregister_shortcut(next);
            }
            return;
        }
        let old = std::mem::replace(&mut self.shortcut_id, next);
        self.shortcut_problem = match (&handle, old) {
            (Some(handle), Some(old)) => handle
                .unregister_shortcut(old)
                .err()
                .map(|error| format!("Could not release previous shortcut ({error})")),
            _ => None,
        };
        self.recording_shortcut = false;
        self.update_tray_tooltip();
    }

    pub fn toggle_input_alert(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.notify_input = !priorities.notify_input;
        self.save(priorities);
    }

    pub fn toggle_output_alert(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.notify_output = !priorities.notify_output;
        self.save(priorities);
    }

    pub fn toggle_camera_alert(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.notify_camera = !priorities.notify_camera;
        self.save(priorities);
    }

    pub fn toggle_stereo_hfp(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.stereo_hfp = !priorities.stereo_hfp;
        if self.save(priorities) {
            self.airpods_status = None;
        }
    }

    fn publish_alerts(&self) {
        let bits = [
            (self.priorities.notify_input, MIC_ALERT),
            (self.priorities.notify_output, OUTPUT_ALERT),
            (self.priorities.notify_camera, CAMERA_ALERT),
            (self.priorities.stereo_hfp, STEREO_HFP),
        ]
        .into_iter()
        .filter_map(|(enabled, bit)| enabled.then_some(bit))
        .fold(0, |bits, bit| bits | bit);
        self.alerts.store(bits, Ordering::Relaxed);
    }

    fn save(&mut self, priorities: Priorities) -> bool {
        if self.handle.is_some()
            && let Err(error) = priorities.save()
        {
            self.problem = Some(error);
            return false;
        }
        self.priorities = priorities;
        self.publish_alerts();
        self.problem = None;
        true
    }

    pub fn choose(&mut self, index: usize) {
        let results = self.results();
        let Some(device) = results.get(index) else {
            return;
        };
        if self.handle.is_some() {
            if let Err(error) = audio::select(device) {
                self.problem = Some(error);
                return;
            }
            self.dismiss();
            self.refresh(false);
        } else {
            let (id, direction) = (device.id, device.direction);
            for device in self
                .devices
                .iter_mut()
                .filter(|device| device.direction == direction)
            {
                device.active = device.id == id;
            }
        }
    }

    fn update_controls(&mut self) {
        self.controls = match (self.handle.is_some(), self.results().get(self.selected)) {
            (true, Some(device)) => audio::controls(device),
            (false, Some(_)) => audio::Controls {
                volume: Some(0.65),
                muted: Some(false),
            },
            (_, None) => audio::Controls {
                volume: None,
                muted: None,
            },
        };
    }

    pub fn adjust_volume(&mut self, delta: f32) {
        let Some(level) = self.controls.volume else {
            return;
        };
        let value = (level + delta).clamp(0.0, 1.0);
        if self.handle.is_none() {
            self.controls.volume = Some(value);
            return;
        }
        if let Some(device) = self.results().get(self.selected) {
            self.problem = audio::set_volume(device, value).err();
            self.update_controls();
        }
    }

    pub fn toggle_mute(&mut self) {
        let Some(muted) = self.controls.muted else {
            return;
        };
        if self.handle.is_none() {
            self.controls.muted = Some(!muted);
            return;
        }
        if let Some(device) = self.results().get(self.selected) {
            self.problem = audio::set_muted(device, !muted).err();
            self.update_controls();
        }
    }

    pub fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.query.is_composing() {
            return false;
        }
        match event.key {
            Key::Left | Key::Right if self.query.text.is_empty() && !event.mods.cmd => {
                let direction = if event.key == Key::Left {
                    Direction::Output
                } else {
                    Direction::Input
                };
                self.select_direction(direction);
                self.reveal_selected(tx);
            }
            Key::Up | Key::Down => {
                let delta = if event.key == Key::Up { -1 } else { 1 };
                if event.mods.cmd {
                    self.reorder(delta);
                } else {
                    self.move_selection(delta);
                }
                self.reveal_selected(tx);
            }
            Key::Command('m') if !tx.key_repeat() => self.toggle_mute(),
            Key::Command('-') => self.adjust_volume(-0.05),
            Key::Command('=') => self.adjust_volume(0.05),
            Key::Command('i') if !tx.key_repeat() => self.toggle_input_alert(),
            Key::Command('o') if !tx.key_repeat() => self.toggle_output_alert(),
            Key::Command('k') if !tx.key_repeat() => self.toggle_camera_alert(),
            Key::Enter if !tx.key_repeat() && self.query.focused => self.choose(self.selected),
            Key::Enter if !self.query.focused => return false,
            Key::Enter => {}
            Key::Escape if self.settings_open => {
                self.settings_open = false;
                tx.focus("device-search", true);
            }
            Key::Escape => self.dismiss(),
            Key::Command(',') if !tx.key_repeat() => self.toggle_settings(tx),
            Key::Command('t') if !tx.key_repeat() => self.toggle_automatic(),
            Key::Command('q') => tx.quit(),
            _ => return false,
        }
        true
    }
}

pub fn device_key(device: &Device) -> String {
    format!("device-{}-{}", device.direction.label(), device.uid)
}

pub fn list_key(direction: Direction) -> &'static str {
    match direction {
        Direction::Output => "outputs-scroll",
        Direction::Input => "inputs-scroll",
    }
}

fn same_devices(previous: &[Device], current: &[Device], direction: Direction) -> bool {
    let count = |devices: &[Device]| {
        devices
            .iter()
            .filter(|device| device.direction == direction)
            .count()
    };
    count(previous) == count(current)
        && previous
            .iter()
            .filter(|device| device.direction == direction)
            .all(|previous| {
                current
                    .iter()
                    .any(|device| device.direction == direction && device.uid == previous.uid)
            })
}
