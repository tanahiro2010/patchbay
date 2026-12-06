use std::sync::{
    Arc, Weak,
    atomic::{AtomicU8, Ordering},
};

use rune::{AppHandle, Curve, Easing, Key, KeyEvent, TextEdit, Tray, Tx};

use crate::activity::{MIC_ALERT, OUTPUT_ALERT, STEREO_HFP};
use crate::audio::{self, Device, Direction};
use crate::priorities::Priorities;

pub const WIDTH: f32 = 360.0;
pub const DEVICE_LIST: &str = "devices-scroll";

pub struct Picker {
    handle: Option<AppHandle<Self>>,
    tray: Weak<Tray>,
    devices: Vec<Device>,
    pub query: TextEdit,
    pub selected: usize,
    pub drop_target: Option<String>,
    pub priorities: Priorities,
    pub problem: Option<String>,
    pub airpods_status: Option<String>,
    pub controls: audio::Controls,
    pub settings_open: bool,
    alerts: Arc<AtomicU8>,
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
            devices: Vec::new(),
            query: TextEdit::new(""),
            selected: 0,
            drop_target: None,
            priorities: Priorities::default(),
            problem: None,
            airpods_status: None,
            controls: audio::Controls {
                volume: None,
                muted: None,
            },
            settings_open: false,
            alerts: Arc::default(),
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

        let changed = [Direction::Output, Direction::Input].map(|direction| {
            apply_automatic
                && self.priorities.automatic
                && (!self.initialised || !same_devices(&self.devices, &devices, direction))
        });
        self.initialised = true;
        self.devices = devices;
        for (direction, changed) in [Direction::Output, Direction::Input]
            .into_iter()
            .zip(changed)
        {
            if changed {
                self.apply_priority(direction);
            }
        }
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
        tx.focus("device-search", false);
        self.reveal_selected(tx);
        self.update_controls();
        if let Some(handle) = &self.handle {
            crate::tray_anchor::place(handle, self.tray.upgrade().as_deref(), WIDTH, click);
            handle.open();
        }
    }

    pub fn dismiss(&mut self) {
        self.settings_open = false;
        self.drop_target = None;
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
            tx.scroll_into_view_in(DEVICE_LIST, device_key(device));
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

    fn reorder(&mut self, delta: isize, tx: &mut Tx) {
        if let Some(destination) = self.selected.checked_add_signed(delta) {
            self.move_priority(self.selected, destination, tx);
        }
    }

    pub fn drag_priority(
        &mut self,
        source: &str,
        target: Option<&str>,
        finished: bool,
        tx: &mut Tx,
    ) {
        self.drop_target = None;
        let Some(target) = target.filter(|target| *target != source) else {
            return;
        };
        let results = self.results();
        let (Some(from), Some(to)) = (
            results
                .iter()
                .position(|device| device_key(device) == source),
            results
                .iter()
                .position(|device| device_key(device) == target),
        ) else {
            return;
        };
        if results[from].direction != results[to].direction {
            return;
        }
        if finished {
            self.move_priority(from, to, tx);
            self.reveal_selected(tx);
        } else {
            self.drop_target = Some(target.to_owned());
        }
    }

    fn move_priority(&mut self, from: usize, to: usize, tx: &mut Tx) {
        let results = self.results();
        let (Some(source), Some(target)) = (results.get(from), results.get(to)) else {
            return;
        };
        if source.direction != target.direction || from == to {
            return;
        }
        let (uid, direction) = (source.uid.clone(), source.direction);
        let mut priorities = self.priorities.clone();
        priorities.move_group(
            &self.devices,
            direction,
            &results[from.min(to)..=from.max(to)],
            from < to,
        );
        if self.save(priorities) {
            self.priorities.sort(&mut self.devices);
            if self.priorities.automatic {
                self.apply_priority(direction);
            }
            self.reselect(Some((&uid, direction)));
            tx.animated();
            tx.motion_curve(Curve::tween(0.22, Easing::EASE_IN_OUT));
        }
    }

    pub fn toggle_automatic(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.automatic = !priorities.automatic;
        let enabled = priorities.automatic;
        if self.save(priorities) && enabled {
            self.apply_priority(Direction::Output);
            self.apply_priority(Direction::Input);
            self.update_controls();
        }
    }

    fn apply_priority(&mut self, direction: Direction) {
        let Some(device) = self
            .devices
            .iter()
            .find(|device| device.direction == direction)
        else {
            return;
        };
        if device.active {
            return;
        }
        if self.handle.is_some()
            && let Err(error) = audio::select(device)
        {
            self.problem = Some(error);
            return;
        }
        self.mark_active(device.id, direction);
    }

    fn mark_active(&mut self, id: u32, direction: Direction) {
        for device in self
            .devices
            .iter_mut()
            .filter(|device| device.direction == direction)
        {
            device.active = device.id == id;
        }
    }

    pub fn toggle_settings(&mut self, tx: &mut Tx) {
        self.settings_open = !self.settings_open;
        tx.animated();
        tx.focus("settings", tx.by_keys());
    }

    pub fn connect_tray(&mut self, tray: Weak<Tray>) {
        self.tray = tray;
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
            self.mark_active(device.id, device.direction);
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
            Key::Up | Key::Down | Key::Command('j' | 'k') => {
                let delta = if matches!(event.key, Key::Up | Key::Command('k')) {
                    -1
                } else {
                    1
                };
                if event.mods.cmd {
                    self.reorder(delta, tx);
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
