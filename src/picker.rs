use std::collections::HashSet;
use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, AtomicU8, Ordering},
    mpsc::{self, Sender},
};
use std::thread;
use std::time::Duration;

use rune::{AppHandle, Curve, Easing, Key, KeyEvent, Tray, Tx};

use crate::activity::{MIC_ALERT, OUTPUT_ALERT, STEREO_HFP};
use crate::audio::{self, Device, Direction};
use crate::displays::{self, DisplayPanel};
use crate::priorities::Priorities;

pub const WIDTH: f32 = 360.0;
pub const DEVICE_LIST: &str = "devices-scroll";
pub const AUDIO_HEADER: &str = "audio-header";

#[derive(Default)]
struct ControlSlot {
    device: Option<(u32, String)>,
    controls: audio::Controls,
    watcher: Option<audio::Watcher>,
    external_volume: Option<f32>,
    external_muted: Option<bool>,
    external_attempted: bool,
    external_cancelled: Option<Arc<AtomicBool>>,
    external_writer: Option<Sender<ExternalWrite>>,
    volume_revision: Arc<std::sync::atomic::AtomicU64>,
    volume_previewing: bool,
    volume_writes_pending: usize,
    mute_revision: Arc<std::sync::atomic::AtomicU64>,
    mute_writes_pending: usize,
}

#[derive(Clone, Copy)]
enum ExternalWrite {
    Volume { value: f32, original: f32 },
    Mute { muted: bool, original: bool },
}

fn control_index(direction: Direction) -> usize {
    usize::from(direction == Direction::Output)
}

fn poll_external_controls(
    handle: AppHandle<Picker>,
    device: Device,
    identity: (u32, String),
    cancelled: Arc<AtomicBool>,
    volume_revision: Arc<std::sync::atomic::AtomicU64>,
    mute_revision: Arc<std::sync::atomic::AtomicU64>,
) {
    thread::spawn(move || {
        loop {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let volume_revision_snapshot = volume_revision.load(Ordering::Relaxed);
            let mute_revision_snapshot = mute_revision.load(Ordering::Relaxed);
            let native = audio::native_controls(&device);
            let controls = audio::external_controls(&device);
            let unavailable = controls.is_none();
            handle.update_if({
                let identity = identity.clone();
                let volume_revision = volume_revision.clone();
                let mute_revision = mute_revision.clone();
                let cancelled = cancelled.clone();
                move |picker, _| {
                    if !picker.shown || cancelled.load(Ordering::Relaxed) {
                        return false;
                    }
                    let slot = &mut picker.controls[control_index(Direction::Output)];
                    if slot.device.as_ref() != Some(&identity) {
                        return false;
                    }
                    let mut changed = false;
                    if native.volume.is_none()
                        && !slot.volume_previewing
                        && slot.volume_writes_pending == 0
                        && volume_revision.load(Ordering::Relaxed) == volume_revision_snapshot
                    {
                        let volume = controls.and_then(|controls| controls.volume);
                        changed |= slot.controls.volume != volume || slot.external_volume != volume;
                        slot.external_volume = volume;
                        slot.controls.volume = volume;
                    }
                    if native.muted.is_none()
                        && slot.mute_writes_pending == 0
                        && mute_revision.load(Ordering::Relaxed) == mute_revision_snapshot
                    {
                        let muted = controls.and_then(|controls| controls.muted);
                        changed |= slot.controls.muted != muted || slot.external_muted != muted;
                        slot.external_muted = muted;
                        slot.controls.muted = muted;
                    }
                    changed
                }
            });
            if unavailable {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }

        handle.update_if(move |picker, _| {
            let slot = &mut picker.controls[control_index(Direction::Output)];
            if slot.device.as_ref() == Some(&identity)
                && slot
                    .external_cancelled
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, &cancelled))
            {
                slot.external_cancelled = None;
                true
            } else {
                false
            }
        });
    });
}

fn start_external_writer(
    handle: AppHandle<Picker>,
    device: Device,
    identity: (u32, String),
) -> Sender<ExternalWrite> {
    let (sender, receiver) = mpsc::channel::<ExternalWrite>();
    thread::spawn(move || {
        for request in receiver {
            let still_active = audio::devices().is_ok_and(|devices| {
                devices.iter().any(|current| {
                    current.id == identity.0
                        && current.uid == identity.1
                        && current.direction == Direction::Output
                        && current.active
                })
            });
            let result = if still_active {
                match request {
                    ExternalWrite::Volume { value, .. } => audio::set_volume(&device, value),
                    ExternalWrite::Mute { muted, .. } => audio::set_muted(&device, muted),
                }
            } else {
                Err("The active output changed before its control update".to_owned())
            };
            let request_identity = identity.clone();
            handle.update(move |picker, _| {
                if !picker
                    .controlled_device(Direction::Output)
                    .is_some_and(|current| {
                        current.id == request_identity.0 && current.uid == request_identity.1
                    })
                {
                    return;
                }
                let slot = &mut picker.controls[control_index(Direction::Output)];
                match request {
                    ExternalWrite::Volume { value, original } => {
                        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
                        slot.volume_writes_pending = slot.volume_writes_pending.saturating_sub(1);
                        if slot.volume_writes_pending == 0
                            && !slot.volume_previewing
                            && slot.controls.volume == Some(value)
                        {
                            let error = result.err();
                            if error.is_some() {
                                slot.external_volume = Some(original);
                                slot.controls.volume = Some(original);
                            } else {
                                slot.external_volume = Some(value);
                                slot.controls.volume = Some(value);
                            }
                            picker.problem = error;
                        }
                    }
                    ExternalWrite::Mute { muted, original } => {
                        slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                        slot.mute_writes_pending = slot.mute_writes_pending.saturating_sub(1);
                        if slot.mute_writes_pending == 0 && slot.controls.muted == Some(muted) {
                            let error = result.err();
                            if error.is_some() {
                                slot.external_muted = Some(original);
                                slot.controls.muted = Some(original);
                            } else {
                                slot.external_muted = Some(muted);
                                slot.controls.muted = Some(muted);
                            }
                            picker.problem = error;
                        }
                    }
                }
                picker.update_controls();
            });
        }
    });
    sender
}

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
    controls: [ControlSlot; 2],
    shown: bool,
    pub audio_open: bool,
    pub displays: DisplayPanel,
    bluetooth_pending: HashSet<String>,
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
            controls: [ControlSlot::default(), ControlSlot::default()],
            shown: false,
            audio_open: true,
            displays: DisplayPanel::default(),
            bluetooth_pending: HashSet::new(),
            settings_open: false,
            visibility_open: false,
            alerts: Arc::default(),
            initialised: false,
        }
    }

    pub fn preview() -> Self {
        let mut picker = Self {
            displays: DisplayPanel::fixture(),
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
                available: true,
                bluetooth: index == 0,
                supports_stereo_hfp: index == 0,
            })
            .collect(),
            ..Self::empty()
        };
        picker.priorities.sort(&mut picker.devices);
        picker.selected = picker
            .devices
            .iter()
            .position(|device| device.direction == Direction::Output && device.active)
            .unwrap_or_default();
        picker.update_controls();
        picker
    }

    pub fn fixture(handle: AppHandle<Self>) -> Self {
        Self {
            handle: Some(handle),
            ..Self::preview()
        }
    }

    pub fn preview_bluetooth(&mut self) {
        for (id, direction) in [(900, Direction::Input), (901, Direction::Output)] {
            self.devices.push(Device {
                id,
                uid: format!("Bluetooth:08-00-27-10-20-30:{}", direction.label()),
                name: "Sony Headphones".to_owned(),
                direction,
                active: false,
                available: false,
                bluetooth: true,
                supports_stereo_hfp: false,
            });
        }
        self.priorities.sort(&mut self.devices);
        self.selected = self
            .devices
            .iter()
            .position(|device| !device.available)
            .unwrap_or_default();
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
                device.available
                    && device.direction == Direction::Output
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
        let mut priorities = self.priorities.clone();
        if priorities.remember_bluetooth(&devices) {
            self.save(priorities);
        }
        devices.extend(self.priorities.disconnected_bluetooth(&devices));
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
        self.shown = true;
        for slot in &mut self.controls {
            if let Some(cancelled) = slot.external_cancelled.take() {
                cancelled.store(true, Ordering::Relaxed);
            }
            slot.external_volume = None;
            slot.external_muted = None;
            slot.external_attempted = false;
            slot.volume_previewing = false;
            slot.volume_revision.fetch_add(1, Ordering::Relaxed);
            slot.mute_revision.fetch_add(1, Ordering::Relaxed);
        }
        if self.live_audio {
            self.refresh(true);
        }
        self.selected = self
            .visible_devices()
            .iter()
            .position(|device| device.direction == Direction::Output && device.active)
            .unwrap_or(0);
        self.focus_audio(tx, false);
        self.update_controls();
        if self.displays.expanded
            && self.live_audio
            && let Some(handle) = self.handle.clone()
        {
            self.displays.start(handle);
        }
        if let Some(handle) = &self.handle {
            crate::tray_anchor::place(handle, self.tray.upgrade().as_deref(), WIDTH, click);
            handle.open();
        }
    }

    pub fn dismiss(&mut self) {
        self.shown = false;
        self.displays.stop();
        for slot in &mut self.controls {
            slot.watcher = None;
            if let Some(cancelled) = slot.external_cancelled.take() {
                cancelled.store(true, Ordering::Relaxed);
            }
        }
        self.settings_open = false;
        self.visibility_open = false;
        self.drop_target = None;
        if let Some(handle) = &self.handle {
            handle.hide();
        }
    }

    fn focus_audio(&self, tx: &mut Tx, visible: bool) {
        if self.audio_open {
            tx.focus(DEVICE_LIST, visible);
            self.reveal_selected(tx);
        } else {
            tx.focus(AUDIO_HEADER, visible);
        }
    }

    pub fn toggle_audio(&mut self, tx: &mut Tx) {
        self.audio_open = !self.audio_open;
        self.focus_audio(tx, true);
    }

    pub fn toggle_displays(&mut self, tx: &mut Tx) {
        self.displays.expanded = !self.displays.expanded;
        if self.displays.expanded {
            if self.live_audio
                && let Some(handle) = self.handle.clone()
            {
                self.displays.start(handle);
            }
        } else {
            self.displays.stop();
        }
        tx.focus(displays::HEADER, true);
    }

    fn move_selection(&mut self, delta: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.visible_devices().len().saturating_sub(1));
    }

    fn reveal_selected(&self, tx: &mut Tx) {
        if let Some(device) = self.visible_devices().get(self.selected) {
            tx.scroll_into_view_in(device_scroll(device.direction), device_key(device));
        }
    }

    fn select_direction(&mut self, direction: Direction) {
        if let Some(index) = self
            .visible_devices()
            .iter()
            .position(|device| device.direction == direction)
        {
            self.selected = index;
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
        let Some(device) = self.devices.iter().find(|device| {
            device.available && device.direction == direction && !self.priorities.is_hidden(device)
        }) else {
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

    pub fn toggle_bluetooth_disconnection(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.bluetooth_disconnection = !priorities.bluetooth_disconnection;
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
    }

    fn choose(&mut self, index: usize) {
        let devices = self.visible_devices();
        let Some(device) = devices.get(index) else {
            return;
        };
        if !device.available {
            self.set_bluetooth_connection(&device_key(device), true);
            return;
        }
        if self.live_audio {
            if let Err(error) = audio::select(device) {
                self.problem = Some(error);
                return;
            }
            self.dismiss();
            self.refresh(false);
        } else {
            self.mark_active(device.id, device.direction);
            self.update_controls();
        }
    }

    pub fn set_bluetooth_connection(&mut self, key: &str, connect: bool) {
        let Some(device) = self.devices.iter().find(|device| device_key(device) == key) else {
            return;
        };
        if !device.bluetooth
            || device.available == connect
            || (!connect && !self.priorities.bluetooth_disconnection)
        {
            return;
        }
        let Some(address) = audio::address_from_audio_uid(&device.uid) else {
            return;
        };
        if !self.live_audio {
            for route in &mut self.devices {
                if audio::address_from_audio_uid(&route.uid).as_ref() == Some(&address) {
                    route.available = connect;
                    route.active &= connect;
                }
            }
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if !self.bluetooth_pending.insert(address.clone()) {
            return;
        }
        self.problem = None;
        let uid = device.uid.clone();
        thread::spawn(move || {
            let result = if connect {
                audio::reconnect(&uid)
            } else {
                audio::disconnect(&uid)
            };
            handle.update(move |picker, _| {
                picker.bluetooth_pending.remove(&address);
                picker.refresh(true);
                if let Err(error) = result {
                    picker.problem = Some(error.to_string());
                }
            });
        });
    }

    pub fn controlled_device(&self, direction: Direction) -> Option<&Device> {
        self.devices
            .iter()
            .find(|device| device.available && device.direction == direction && device.active)
    }

    pub fn controls(&self, direction: Direction) -> audio::Controls {
        self.controls[control_index(direction)].controls
    }

    fn update_controls(&mut self) {
        for direction in [Direction::Input, Direction::Output] {
            let device = self.controlled_device(direction).cloned();
            let identity = device
                .as_ref()
                .map(|device| (device.id, device.uid.clone()));
            let slot = &mut self.controls[control_index(direction)];
            if slot.device != identity {
                if let Some(cancelled) = slot.external_cancelled.take() {
                    cancelled.store(true, Ordering::Relaxed);
                }
                slot.device = identity.clone();
                slot.watcher = None;
                slot.external_volume = None;
                slot.external_muted = None;
                slot.external_attempted = false;
                slot.external_writer = None;
                slot.volume_previewing = false;
                slot.volume_writes_pending = 0;
                slot.mute_writes_pending = 0;
                slot.volume_revision.fetch_add(1, Ordering::Relaxed);
                slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                slot.controls = if !self.live_audio && device.is_some() {
                    audio::Controls {
                        volume: Some(0.65),
                        muted: Some(false),
                    }
                } else {
                    audio::Controls::default()
                };
            }
            if self.live_audio
                && let Some(device) = device.as_ref()
            {
                let native = audio::native_controls(device);
                let local_volume = (slot.volume_previewing || slot.volume_writes_pending > 0)
                    .then_some(slot.controls.volume)
                    .flatten();
                let local_muted = (slot.mute_writes_pending > 0)
                    .then_some(slot.controls.muted)
                    .flatten();
                slot.controls = native;
                if let Some(local_volume) = local_volume {
                    slot.controls.volume = Some(local_volume);
                } else if native.volume.is_some() {
                    slot.external_volume = None;
                } else if direction == Direction::Output {
                    slot.controls.volume = slot.external_volume;
                }
                if let Some(local_muted) = local_muted {
                    slot.controls.muted = Some(local_muted);
                } else if native.muted.is_some() {
                    slot.external_muted = None;
                } else if direction == Direction::Output {
                    slot.controls.muted = slot.external_muted;
                }
                if self.shown
                    && slot.watcher.is_none()
                    && (native.volume.is_some() || native.muted.is_some())
                    && let Some(handle) = self.handle.clone()
                {
                    slot.watcher = audio::watch_controls(device, native, move || {
                        handle.update(|picker, _| picker.update_controls());
                    })
                    .ok();
                }
                if self.shown
                    && direction == Direction::Output
                    && (native.volume.is_none() || native.muted.is_none())
                    && !slot.external_attempted
                    && let Some(handle) = self.handle.clone()
                {
                    slot.external_attempted = true;
                    let cancelled = Arc::new(AtomicBool::new(false));
                    slot.external_cancelled = Some(cancelled.clone());
                    if let Some(identity) = identity.clone() {
                        poll_external_controls(
                            handle,
                            device.clone(),
                            identity,
                            cancelled,
                            slot.volume_revision.clone(),
                            slot.mute_revision.clone(),
                        );
                    }
                }
            }
        }
    }

    pub fn adjust_volume(&mut self, direction: Direction, delta: f32) {
        if let Some(level) = self.controls(direction).volume {
            self.set_volume(direction, level + delta);
        }
    }

    pub fn set_volume(&mut self, direction: Direction, value: f32) {
        let value = value.clamp(0.0, 1.0);
        let Some(current) = self.controls(direction).volume else {
            return;
        };
        if !value.is_finite() || value == current {
            return;
        }
        let slot = &mut self.controls[control_index(direction)];
        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
        slot.controls.volume = Some(value);
        self.commit_volume(direction, value, current);
    }

    pub fn preview_volume(&mut self, direction: Direction, value: f32) {
        if value.is_finite() {
            let slot = &mut self.controls[control_index(direction)];
            slot.volume_revision.fetch_add(1, Ordering::Relaxed);
            slot.volume_previewing = true;
            slot.controls.volume = Some(value.clamp(0.0, 1.0));
        }
    }

    pub fn finish_drag_volume(
        &mut self,
        direction: Direction,
        value: f32,
        original: f32,
        commit: bool,
    ) {
        let value = value.clamp(0.0, 1.0);
        let slot = &mut self.controls[control_index(direction)];
        slot.volume_previewing = false;
        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
        if commit && value.is_finite() && value != original {
            self.commit_volume(direction, value, original);
        }
    }

    fn commit_volume(&mut self, direction: Direction, value: f32, original: f32) {
        if !self.live_audio {
            self.controls[control_index(direction)].controls.volume = Some(value);
            return;
        }
        let Some(device) = self.controlled_device(direction).cloned() else {
            return;
        };
        let uses_external =
            direction == Direction::Output && audio::native_controls(&device).volume.is_none();
        if uses_external {
            let Some(handle) = self.handle.clone() else {
                self.controls[control_index(direction)].controls.volume = Some(original);
                return;
            };
            let identity = (device.id, device.uid.clone());
            let slot = &mut self.controls[control_index(direction)];
            let writer = slot
                .external_writer
                .get_or_insert_with(|| start_external_writer(handle, device, identity));
            if writer
                .send(ExternalWrite::Volume { value, original })
                .is_err()
            {
                slot.external_writer = None;
                slot.external_volume = Some(original);
                slot.controls.volume = Some(original);
                self.problem = Some("BetterDisplay volume writer stopped unexpectedly".to_owned());
            } else {
                slot.volume_writes_pending = slot.volume_writes_pending.saturating_add(1);
            }
        } else {
            self.problem = audio::set_volume(&device, value).err();
            if self.problem.is_some() {
                self.controls[control_index(direction)].controls.volume = Some(original);
            }
            self.update_controls();
        }
    }

    pub fn toggle_mute(&mut self, direction: Direction) {
        let Some(muted) = self.controls(direction).muted else {
            return;
        };
        if !self.live_audio {
            self.controls[control_index(direction)].controls.muted = Some(!muted);
        } else if let Some(device) = self.controlled_device(direction).cloned() {
            let next = !muted;
            if direction == Direction::Output && audio::native_controls(&device).muted.is_none() {
                let Some(handle) = self.handle.clone() else {
                    return;
                };
                let identity = (device.id, device.uid.clone());
                let slot = &mut self.controls[control_index(direction)];
                slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                slot.controls.muted = Some(next);
                let writer = slot
                    .external_writer
                    .get_or_insert_with(|| start_external_writer(handle, device, identity));
                if writer
                    .send(ExternalWrite::Mute {
                        muted: next,
                        original: muted,
                    })
                    .is_err()
                {
                    slot.external_writer = None;
                    slot.external_muted = Some(muted);
                    slot.controls.muted = Some(muted);
                    self.problem = Some("External control writer stopped unexpectedly".to_owned());
                } else {
                    slot.mute_writes_pending = slot.mute_writes_pending.saturating_add(1);
                }
            } else {
                self.problem = audio::set_muted(&device, next).err();
            }
            self.update_controls();
        }
    }

    pub fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match event.key {
            Key::Left | Key::Right if self.audio_open && !event.mods.cmd => {
                let direction = if event.key == Key::Left {
                    Direction::Output
                } else {
                    Direction::Input
                };
                self.select_direction(direction);
                tx.focus(DEVICE_LIST, true);
                self.reveal_selected(tx);
            }
            Key::Up | Key::Down | Key::Command('j' | 'k') if self.audio_open => {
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
            Key::Command('m') if !tx.key_repeat() => self.toggle_mute(Direction::Output),
            Key::Command('-') => self.adjust_volume(Direction::Output, -0.05),
            Key::Command('=') => self.adjust_volume(Direction::Output, 0.05),
            Key::Command('[') if self.displays.expanded => self.displays.adjust_selected(-0.05),
            Key::Command(']') if self.displays.expanded => self.displays.adjust_selected(0.05),
            Key::Command('i') if !tx.key_repeat() => self.toggle_input_alert(),
            Key::Command('o') if !tx.key_repeat() => self.toggle_output_alert(),
            Key::Enter
                if self.audio_open && (tx.focused().is_none() || tx.focus_within(DEVICE_LIST)) =>
            {
                let reconnect = self
                    .visible_devices()
                    .get(self.selected)
                    .is_some_and(|device| device.bluetooth && !device.available);
                if (reconnect || !self.priorities.automatic) && !tx.key_repeat() {
                    self.choose(self.selected);
                }
            }
            Key::Escape if self.settings_open => {
                self.settings_open = false;
                self.focus_audio(tx, true);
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

pub fn device_scroll(direction: Direction) -> &'static str {
    match direction {
        Direction::Input => "input-devices-scroll",
        Direction::Output => "output-devices-scroll",
    }
}

fn same_devices(
    previous: &[Device],
    current: &[Device],
    direction: Direction,
    priorities: &Priorities,
) -> bool {
    let visible = |device: &&Device| {
        device.available && device.direction == direction && !priorities.is_hidden(device)
    };
    let mut previous = previous.iter().filter(visible);
    let current = current.iter().filter(visible);
    previous.clone().count() == current.clone().count()
        && previous.all(|previous| current.clone().any(|device| device.uid == previous.uid))
}
