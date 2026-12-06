use std::sync::{
    Arc, Weak,
    atomic::{AtomicU8, Ordering},
};

use rune::{AppHandle, Curve, Easing, Key, KeyEvent, Tray, Tx};

use crate::activity::{MIC_ALERT, OUTPUT_ALERT, STEREO_HFP};
use crate::audio::{self, Device, Direction};
use crate::priorities::Priorities;

pub const WIDTH: f32 = 360.0;
pub const DEVICE_LIST: &str = "devices-scroll";

pub struct Picker {
    handle: Option<AppHandle<Self>>,
    live_audio: bool,
    tray: Weak<Tray>,
    devices: Vec<Device>,
    pub selected: usize,
    pub drop_target: Option<String>,
    pub priorities: Priorities,
    pub problem: Option<String>,
    pub airpods_status: Option<(u32, String)>,
    pub controls: audio::Controls,
    pub settings_open: bool,
    pub visibility_open: bool,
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
            live_audio: true,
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
            live_audio: false,
            tray: Weak::new(),
            devices: Vec::new(),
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
            visibility_open: false,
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
                supports_stereo_hfp: index == 0,
            })
            .collect(),
            ..Self::empty()
        };
        picker.update_controls();
        picker
    }

    pub fn fixture(handle: AppHandle<Self>) -> Self {
        Self {
            handle: Some(handle),
            ..Self::preview()
        }
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    pub fn visible_devices(&self) -> Vec<&Device> {
        self.devices
            .iter()
            .filter(|device| !self.priorities.is_hidden(device))
            .collect()
    }

    pub fn selected_airpods(&self) -> Option<&Device> {
        self.visible_devices()
            .get(self.selected)
            .copied()
            .filter(|device| {
                device.direction == Direction::Output
                    && (device.supports_stereo_hfp
                        || device.name.to_ascii_lowercase().contains("airpods"))
            })
    }

    pub fn refresh(&mut self, apply_automatic: bool) {
        let selected = self
            .visible_devices()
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
                && (!self.initialised
                    || !same_devices(&self.devices, &devices, direction, &self.priorities))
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
        let devices = self.visible_devices();
        self.selected = selected
            .and_then(|(uid, direction)| {
                devices
                    .iter()
                    .position(|device| device.uid == uid && device.direction == direction)
            })
            .unwrap_or_else(|| self.selected.min(devices.len().saturating_sub(1)));
        self.update_controls();
    }

    pub fn open(&mut self, tx: &mut Tx) {
        self.open_at(tx, None);
    }

    pub fn open_at(&mut self, tx: &mut Tx, click: Option<crate::tray_anchor::ClickPoint>) {
        self.problem = None;
        if self.live_audio {
            self.refresh(true);
        }
        self.selected = self
            .visible_devices()
            .iter()
            .position(|device| device.direction == Direction::Output && device.active)
            .unwrap_or(0);
        tx.focus(DEVICE_LIST, false);
        self.reveal_selected(tx);
        self.update_controls();
        if let Some(handle) = &self.handle {
            crate::tray_anchor::place(handle, self.tray.upgrade().as_deref(), WIDTH, click);
            handle.open();
        }
    }

    pub fn dismiss(&mut self) {
        self.settings_open = false;
        self.visibility_open = false;
        self.drop_target = None;
        if let Some(handle) = &self.handle {
            handle.hide();
        }
    }

    fn move_selection(&mut self, delta: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.visible_devices().len().saturating_sub(1));
        self.update_controls();
    }

    fn reveal_selected(&self, tx: &mut Tx) {
        if let Some(device) = self.visible_devices().get(self.selected) {
            tx.scroll_into_view_in(DEVICE_LIST, device_key(device));
        }
    }

    fn select_direction(&mut self, direction: Direction) {
        if let Some(index) = self
            .visible_devices()
            .iter()
            .position(|device| device.direction == direction)
        {
            self.selected = index;
            self.update_controls();
        }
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
        let devices = self.visible_devices();
        let (Some(from), Some(to)) = (
            devices
                .iter()
                .position(|device| device_key(device) == source),
            devices
                .iter()
                .position(|device| device_key(device) == target),
        ) else {
            return;
        };
        if devices[from].direction != devices[to].direction {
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
        let devices = self.visible_devices();
        let (Some(source), Some(target)) = (devices.get(from), devices.get(to)) else {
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
            devices[from.min(to)..=from.max(to)].iter().copied(),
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
            .find(|device| device.direction == direction && !self.priorities.is_hidden(device))
        else {
            return;
        };
        if device.active {
            return;
        }
        if self.live_audio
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

    pub fn toggle_compact_rows(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.compact_rows = !priorities.compact_rows;
        self.save(priorities);
    }

    pub fn toggle_visibility_options(&mut self, tx: &mut Tx) {
        self.visibility_open = !self.visibility_open;
        tx.animated();
    }

    pub fn toggle_device_visibility(&mut self, key: &str) {
        let Some(device) = self.devices.iter().find(|device| device_key(device) == key) else {
            return;
        };
        let selected = self
            .visible_devices()
            .get(self.selected)
            .map(|device| (device.uid.clone(), device.direction));
        let direction = device.direction;
        let mut priorities = self.priorities.clone();
        priorities.toggle_hidden(device);
        if self.save(priorities) {
            if self.priorities.automatic {
                self.apply_priority(direction);
            }
            self.reselect(
                selected
                    .as_ref()
                    .map(|(uid, direction)| (uid.as_str(), *direction)),
            );
        }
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
        if self.live_audio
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

    pub fn select_row(&mut self, index: usize) {
        self.selected = index;
        self.update_controls();
    }

    fn choose(&mut self, index: usize) {
        let devices = self.visible_devices();
        let Some(device) = devices.get(index) else {
            return;
        };
        if self.live_audio {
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
        self.controls = match (self.live_audio, self.visible_devices().get(self.selected)) {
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
        self.set_volume(level + delta);
    }

    pub fn set_volume(&mut self, value: f32) {
        let value = value.clamp(0.0, 1.0);
        let Some(current) = self.controls.volume else {
            return;
        };
        if !value.is_finite() || value == current {
            return;
        }
        if !self.live_audio {
            self.controls.volume = Some(value);
            return;
        }
        if let Some(device) = self.visible_devices().get(self.selected) {
            self.problem = audio::set_volume(device, value).err();
            self.update_controls();
        }
    }

    pub fn toggle_mute(&mut self) {
        let Some(muted) = self.controls.muted else {
            return;
        };
        if !self.live_audio {
            self.controls.muted = Some(!muted);
            return;
        }
        if let Some(device) = self.visible_devices().get(self.selected) {
            self.problem = audio::set_muted(device, !muted).err();
            self.update_controls();
        }
    }

    pub fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match event.key {
            Key::Left | Key::Right if !event.mods.cmd => {
                let direction = if event.key == Key::Left {
                    Direction::Output
                } else {
                    Direction::Input
                };
                self.select_direction(direction);
                tx.focus(DEVICE_LIST, true);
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
                tx.focus(DEVICE_LIST, true);
                self.reveal_selected(tx);
            }
            Key::Command('m') if !tx.key_repeat() => self.toggle_mute(),
            Key::Command('-') => self.adjust_volume(-0.05),
            Key::Command('=') => self.adjust_volume(0.05),
            Key::Command('i') if !tx.key_repeat() => self.toggle_input_alert(),
            Key::Command('o') if !tx.key_repeat() => self.toggle_output_alert(),
            Key::Enter if tx.focused().is_none() || tx.focus_within(DEVICE_LIST) => {
                if !self.priorities.automatic && !tx.key_repeat() {
                    self.choose(self.selected);
                }
            }
            Key::Escape if self.settings_open => {
                self.settings_open = false;
                tx.focus(DEVICE_LIST, true);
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

fn same_devices(
    previous: &[Device],
    current: &[Device],
    direction: Direction,
    priorities: &Priorities,
) -> bool {
    let visible = |device: &&Device| device.direction == direction && !priorities.is_hidden(device);
    let mut previous = previous.iter().filter(visible);
    let current = current.iter().filter(visible);
    previous.clone().count() == current.clone().count()
        && previous.all(|previous| current.clone().any(|device| device.uid == previous.uid))
}
