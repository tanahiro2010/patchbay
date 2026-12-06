use crate::audio_worker::{poll_external_controls, start_external_writer};
use crate::effects::{Effect, Probe, Window};
use crate::messages::{Msg, Report, ReportSink};
use crate::platform::Desktop;
use std::path::PathBuf;
use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, AtomicU8, Ordering},
    mpsc::Sender,
};

use crate::frame::{Frame, Key, KeyInput, Mods, Motion, Step, UiEffect};
use rune::{AppHandle, Tray};

use crate::audio::{self, Control, Device, Direction};
use crate::bluetooth::{Action, Connections, Request, Status};
use crate::displays::{self, DisplayPanel};
use crate::media_keys::policy::{Gate, Latch, MediaKey, Phase, Verdict};
use crate::media_keys::{self, KeyAccess, Outcome, policy};
use crate::priorities::{MenuBarIcon, Priorities, PriorityFile, priorities_path, priority_uid};
#[cfg(test)]
use crate::tray_icon::TrayGlyph;
use crate::tray_icon::{tray_glyph, tray_label};
use device_switcher_core::activity::{MIC_ALERT, OUTPUT_ALERT, STEREO_HFP};

pub const WIDTH: f32 = 360.0;
pub const DEVICE_LIST: &str = "audio-devices";
pub const AUDIO_HEADER: &str = "audio-header";
const FIXTURE_SONY: &str = "08-00-27-10-20-30";
const FIXTURE_DDC_OUTPUT: &str = "Studio Display";
const FIXTURE_DISPLAYS: [(u32, &str); 2] = [(1001, "studio"), (1002, "desk")];

pub enum RowState<'a> {
    Idle,
    InUse,
    Disconnected,
    Connecting,
    Disconnecting,
    Failed(Action, &'a str),
    LidClosed,
}

#[derive(Default)]
struct ControlSlot {
    device: Option<(u32, String)>,
    controls: audio::Controls,
    watcher: Option<audio::Watcher>,
    external_volume: Control<f32>,
    external_muted: Control<bool>,
    external_attempted: bool,
    external_cancelled: Option<Arc<AtomicBool>>,
    external_writer: Option<Sender<ExternalWrite>>,
    volume_revision: Arc<std::sync::atomic::AtomicU64>,
    volume_previewing: bool,
    volume_writes_pending: usize,
    requested_volume: Option<f32>,
    mute_revision: Arc<std::sync::atomic::AtomicU64>,
    mute_writes_pending: usize,
}

#[derive(Clone, Copy)]
pub enum ExternalWrite {
    Volume {
        value: f32,
        original: Control<f32>,
    },
    Mute {
        muted: bool,
        original: Control<bool>,
    },
}

fn control_index(direction: Direction) -> usize {
    usize::from(direction == Direction::Output)
}

pub struct Picker {
    pub version: String,
    double_click_interval: f64,
    desktop: Desktop,
    devices: Vec<Device>,
    pub selected: usize,
    pub drop_target: Option<(String, bool)>,
    pub priorities: Priorities,
    pub problem: Option<String>,
    pub key_access: KeyAccess,
    media_keys: Option<media_keys::Handle>,
    key_trust_deadline: Option<f64>,
    fixture_latch: Latch,
    fixture_trust_deadline: Option<f64>,
    fixture_trusted: bool,
    pub airpods_status: Option<(u32, String)>,
    controls: [ControlSlot; 2],
    shown: bool,
    pub max_height: Option<f32>,
    pub lid_closed: bool,
    pub displays: DisplayPanel,
    paired: Vec<audio::BluetoothDevice>,
    bluetooth: Connections,
    fixture_connections: Vec<(String, Request, f64)>,
    pub settings_open: bool,
    pub visibility_open: bool,
    pub shortcuts_open: bool,
    pub show_shortcuts: bool,
    shortcut_deadline: Option<f64>,
    pending_selection: Option<(String, f64)>,
    pub preview_accent: Option<usize>,
}

impl Picker {
    pub fn new(handle: AppHandle<Self>, alerts: Arc<AtomicU8>) -> Self {
        let mut picker = Self {
            displays: DisplayPanel::live({
                let handle = handle.clone();
                move |session| crate::display_worker::start(handle.clone(), session)
            }),
            ..Self::with_priorities(priorities_path())
        };
        picker.desktop.handle = Some(handle);
        picker.desktop.alerts = alerts;
        picker.desktop.live = true;
        picker.refresh();
        picker.publish_alerts();
        picker
    }

    fn with_priorities(path: Result<PathBuf, String>) -> Self {
        let (priority_file, priorities) = PriorityFile::load(path);
        Self {
            priorities,
            desktop: Desktop::new(priority_file),
            ..Self::empty()
        }
    }

    fn empty() -> Self {
        Self {
            version: String::new(),
            double_click_interval: 0.5,
            desktop: Desktop::new(PriorityFile::InMemory),
            devices: Vec::new(),
            selected: 0,
            drop_target: None,
            priorities: Priorities::default(),
            problem: None,
            key_access: KeyAccess::Off,
            media_keys: None,
            key_trust_deadline: None,
            fixture_latch: Latch::default(),
            fixture_trust_deadline: None,
            fixture_trusted: false,
            airpods_status: None,
            controls: [ControlSlot::default(), ControlSlot::default()],
            shown: false,
            max_height: None,
            lid_closed: false,
            displays: DisplayPanel::default(),
            paired: Vec::new(),
            bluetooth: Connections::default(),
            fixture_connections: Vec::new(),
            settings_open: false,
            visibility_open: false,
            shortcuts_open: false,
            show_shortcuts: false,
            shortcut_deadline: None,
            pending_selection: None,
            preview_accent: None,
        }
    }

    pub fn preview() -> Self {
        let mut picker = Self {
            shown: true,
            displays: DisplayPanel::fixture(),
            devices: [
                ("AirPods Pro", Direction::Output, true),
                ("MacBook Pro Speakers", Direction::Output, false),
                (FIXTURE_DDC_OUTPUT, Direction::Output, false),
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
                can_be_default: true,
                bluetooth: index == 0,
                built_in: name.starts_with("MacBook"),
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
        let mut picker = Self::preview();
        picker.desktop.handle = Some(handle);
        picker.priorities.skip_closed_lid_mic = true;
        picker.add_fixture_bluetooth(FIXTURE_SONY, "Sony Headphones");
        picker.priorities.sort(&mut picker.devices);
        picker.select_active_output();
        picker
    }

    pub fn preview_with_accent(accent: Option<usize>) -> Self {
        Self {
            preview_accent: accent,
            ..Self::preview()
        }
    }

    fn add_fixture_bluetooth(&mut self, address: &str, name: &str) {
        let first_id = 900 + self.devices.len() as u32;
        for (id, direction) in [
            (first_id, Direction::Input),
            (first_id + 1, Direction::Output),
        ] {
            self.devices.push(Device {
                id,
                uid: format!("Bluetooth:{address}:{}", direction.label()),
                name: name.to_owned(),
                direction,
                active: false,
                available: false,
                can_be_default: false,
                bluetooth: true,
                built_in: false,
                supports_stereo_hfp: false,
            });
        }
    }

    pub fn configured(mut self, version: String, double_click_interval: f64) -> Self {
        self.version = version;
        self.double_click_interval = double_click_interval;
        self
    }

    pub fn preview_settings(&mut self) {
        self.preview_bluetooth();
        self.priorities.audio_open = false;
        self.settings_open = true;
        self.visibility_open = true;
        self.shortcuts_open = true;
    }

    pub fn preview_displays(&mut self) {
        self.priorities.audio_open = false;
        self.priorities.displays_open = true;
    }

    pub fn preview_shortcuts(&mut self) {
        self.preview_graphite();
        self.show_shortcuts = true;
    }

    pub fn toggle_shortcuts(&mut self) {
        self.shortcuts_open = !self.shortcuts_open;
    }

    pub fn cancel_drop(&mut self) {
        self.drop_target = None;
    }

    pub fn preview_bluetooth(&mut self) {
        self.add_fixture_bluetooth(FIXTURE_SONY, "Sony Headphones");
        self.priorities.sort(&mut self.devices);
        self.select_active_output();
    }

    pub fn preview_graphite(&mut self) {
        self.preview_accent.get_or_insert(5);
        self.select_device("device-Output-MacBook Pro Speakers");
        self.priorities.displays_open = true;
    }

    pub fn preview_unknown_ddc_volume(&mut self) {
        self.fixture_external_default();
        self.controls[control_index(Direction::Output)].controls = audio::Controls {
            volume: Control::Unknown,
            muted: Control::Known(true),
        };
    }

    pub fn preview_states(&mut self) {
        const FAILED: &str = "08-00-27-10-20-31";
        self.add_fixture_bluetooth(FIXTURE_SONY, "Sony Headphones");
        self.add_fixture_bluetooth(FAILED, "AirPods Max");
        self.priorities.sort(&mut self.devices);
        self.priorities.skip_closed_lid_mic = true;
        self.update_lid(true);
        if let Some(output) = self.controlled_device(Direction::Output).cloned() {
            self.priorities.toggle_hidden(&output);
        }
        self.bluetooth
            .start(FIXTURE_SONY.to_owned(), Action::Connect(Direction::Output));
        if let Some(request) = self
            .bluetooth
            .start(FAILED.to_owned(), Action::Connect(Direction::Output))
        {
            self.bluetooth.fail(FAILED, request, request.timeout());
        }
        self.preview_graphite();
        self.update_controls();
    }

    pub fn preview_full(&mut self) {
        self.preview_states();
        self.add_fixture_bluetooth("08-00-27-10-20-32", "Powerbeats Pro");
        for (name, direction) in [
            ("C922 Pro Stream Webcam", Direction::Input),
            ("iPhone Microphone", Direction::Input),
            ("BlackHole 16ch", Direction::Output),
        ] {
            self.devices.push(Device {
                id: self.devices.len() as u32,
                uid: name.to_owned(),
                name: name.to_owned(),
                direction,
                active: false,
                available: true,
                can_be_default: true,
                bluetooth: false,
                built_in: false,
                supports_stereo_hfp: false,
            });
        }
        self.priorities.sort(&mut self.devices);
        self.displays.levels.truncate(1);
        self.displays.screens.truncate(1);
        self.preview_graphite();
        self.update_controls();
        self.controls[control_index(Direction::Output)]
            .controls
            .muted = Control::Known(true);
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    pub fn visible_devices(&self) -> Vec<&Device> {
        self.devices
            .iter()
            .filter(|device| device.active || !self.is_hidden(device))
            .collect()
    }

    pub fn is_hidden(&self, device: &Device) -> bool {
        self.priorities.is_hidden(device)
    }

    pub fn in_use_stereo_hfp_output(&self) -> Option<&Device> {
        self.controlled_device(Direction::Output)
            .filter(|device| device.supports_stereo_hfp)
    }

    pub fn row_state(&self, device: &Device) -> RowState<'_> {
        match self.bluetooth.status(device) {
            Status::Failed(action, error) => RowState::Failed(action, error),
            Status::Pending(Action::Connect(_)) => RowState::Connecting,
            Status::Pending(Action::Disconnect) => RowState::Disconnecting,
            Status::Idle if self.lid_blocks(device) => RowState::LidClosed,
            Status::Idle if !device.available => RowState::Disconnected,
            Status::Idle if device.active => RowState::InUse,
            Status::Idle => RowState::Idle,
        }
    }

    fn refresh(&mut self) -> bool {
        let previous_lid = self.lid_closed;
        self.lid_closed = self.desktop.lid_is_closed();
        match self.desktop.devices() {
            Ok(devices) => self.update_devices(devices) || previous_lid != self.lid_closed,
            Err(error) => {
                let changed =
                    self.problem.as_ref() != Some(&error) || previous_lid != self.lid_closed;
                self.problem = Some(error);
                changed
            }
        }
    }

    fn update_devices(&mut self, mut devices: Vec<Device>) -> bool {
        let selected = self.selected_key();
        let previous_problem = self.problem.clone();
        let controls = self.controls.each_ref().map(|slot| slot.controls);
        let status_changed = self.bluetooth.observe(&devices);
        let mut priorities = self.priorities.clone();
        if priorities.remember_bluetooth(&devices) {
            if self.desktop.file.allows_automatic_save() {
                self.save(priorities);
            } else {
                self.priorities = priorities;
            }
        }
        if self.desktop.live
            && let Ok(paired) = self.desktop.paired_devices()
        {
            self.paired = paired;
        }
        devices.extend(
            self.priorities
                .disconnected_bluetooth(&devices, &self.paired),
        );
        self.priorities.sort(&mut devices);

        let previous = std::mem::replace(&mut self.devices, devices);
        self.apply_priorities();
        self.reselect(selected.as_deref());
        self.sync_tray();
        self.devices != previous
            || status_changed
            || self.problem != previous_problem
            || self.controls.each_ref().map(|slot| slot.controls) != controls
    }

    pub fn dispatch(&mut self, msg: Msg, frame: Frame<'_>) -> (bool, Vec<UiEffect>) {
        let mut step = Step {
            frame,
            ui: Vec::new(),
        };
        let handled = self.update(msg, &mut step);
        (handled, step.ui)
    }

    fn update(&mut self, msg: Msg, tx: &mut Step<'_>) -> bool {
        match msg {
            Msg::Report(report) => return self.report(report, tx),
            Msg::Open(click) => self.open_at(tx, click),
            Msg::Key(event) => return self.key(&event, tx),
            Msg::ListKey(event) => return self.device_list_key(&event, tx),
            Msg::KeyUp(event) => return self.fixture_key_up(&event, tx),
            Msg::Modifiers(mods) => self.modifiers(mods, tx),
            Msg::Tick(now) => return self.poll(now, tx),
            Msg::ToggleSettings => self.toggle_settings(tx),
            Msg::ToggleVisibility => self.toggle_visibility_options(tx),
            Msg::ToggleDisplays => self.toggle_displays(tx),
            Msg::ToggleAudio => self.toggle_audio(tx),
            Msg::AllowHardwareKeys => self.allow_hardware_keys(tx),
            Msg::SelectAfterClick(key) => self.select_after_click(&key, tx),
            Msg::DoubleClick(key) => self.double_click(&key, tx),
            Msg::Connect(key, connect) => self.set_bluetooth_connection(&key, connect, tx),
            Msg::MovePriority(key, delta) => self.move_device_priority(&key, delta, tx),
            Msg::DragPriority {
                source,
                target,
                finished,
            } => self.drag_priority(&source, target.as_deref(), finished, tx),
        }
        true
    }

    fn report(&mut self, report: Report, tx: &mut Step<'_>) -> bool {
        match report {
            Report::DevicesChanged => self.audio_changed(tx),
            Report::ControlsChanged => {
                self.update_controls();
                true
            }
            Report::AirPods(status) => {
                self.airpods_status = status;
                true
            }
            Report::KeyAccess(access) => self.media_keys_status(access, tx),
            Report::MediaKey(outcome) => self.media_key_applied(outcome),
            Report::DisplaysUpdated {
                session,
                levels,
                screens,
            } => self.displays.refreshed(session, levels, screens),
            Report::BrightnessWritten {
                session,
                uuid,
                result,
            } => {
                self.displays.brightness_written(session, &uuid, result);
                true
            }
            Report::ModeWritten {
                session,
                uuid,
                name,
                result,
            } => {
                if self
                    .displays
                    .resolution_applied(session, &uuid, &name, result)
                {
                    self.screens_reconfigured();
                }
                true
            }
            Report::BluetoothDone {
                address,
                request,
                error,
            } => {
                let changed = self.audio_changed(tx);
                error.is_some_and(|error| self.bluetooth.fail(&address, request, error)) || changed
            }
            Report::ExternalControls {
                identity,
                native,
                controls,
                cancelled,
                volume_revision: volume_revision_snapshot,
                mute_revision: mute_revision_snapshot,
            } => {
                if !self.shown || cancelled.load(Ordering::Relaxed) {
                    return false;
                }
                let slot = &mut self.controls[control_index(Direction::Output)];
                if slot.device.as_ref() != Some(&identity) {
                    return false;
                }
                let mut changed = false;
                if !native.volume.is_available()
                    && !slot.volume_previewing
                    && slot.volume_writes_pending == 0
                    && slot.volume_revision.load(Ordering::Relaxed) == volume_revision_snapshot
                {
                    let volume = controls.volume;
                    changed |= slot.controls.volume != volume || slot.external_volume != volume;
                    slot.external_volume = volume;
                    slot.controls.volume = volume;
                }
                if !native.muted.is_available()
                    && slot.mute_writes_pending == 0
                    && slot.mute_revision.load(Ordering::Relaxed) == mute_revision_snapshot
                {
                    let muted = controls.muted;
                    changed |= slot.controls.muted != muted || slot.external_muted != muted;
                    slot.external_muted = muted;
                    slot.controls.muted = muted;
                }
                changed
            }
            Report::PollStopped {
                identity,
                cancelled,
            } => {
                let slot = &mut self.controls[control_index(Direction::Output)];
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
            }
            Report::ControlWritten {
                identity,
                request,
                result,
            } => {
                if !self
                    .controlled_device(Direction::Output)
                    .is_some_and(|current| current.id == identity.0 && current.uid == identity.1)
                {
                    return true;
                }
                let slot = &mut self.controls[control_index(Direction::Output)];
                match request {
                    ExternalWrite::Volume { value, original } => {
                        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
                        slot.volume_writes_pending = slot.volume_writes_pending.saturating_sub(1);
                        if result.is_ok() {
                            slot.external_volume = Control::Known(value);
                        } else if !slot.external_volume.is_available() {
                            slot.external_volume = original;
                        }
                        if let Some(next) = slot.requested_volume.take() {
                            let previous = slot.external_volume;
                            self.commit_volume(Direction::Output, next, previous);
                        } else {
                            if result.is_err() {
                                slot.controls.volume = slot.external_volume;
                            }
                            self.problem = result.err();
                        }
                    }
                    ExternalWrite::Mute { muted, original } => {
                        slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                        slot.mute_writes_pending = slot.mute_writes_pending.saturating_sub(1);
                        if result.is_ok() {
                            slot.external_muted = Control::Known(muted);
                        } else if !slot.external_muted.is_available() {
                            slot.external_muted = original;
                        }
                        if slot.mute_writes_pending == 0 {
                            slot.controls.muted = slot.external_muted;
                            self.problem = result.err();
                        }
                    }
                }
                self.update_controls();
                true
            }
        }
    }

    fn audio_changed(&mut self, tx: &mut Step<'_>) -> bool {
        let previous: Vec<_> = self.visible_devices().into_iter().map(device_key).collect();
        let changed = self.refresh();
        if self.shown
            && !self
                .visible_devices()
                .into_iter()
                .map(device_key)
                .eq(previous)
        {
            tx.ui.push(UiEffect::Animate(Motion::DeviceList));
        }
        changed
    }

    pub fn selected_key(&self) -> Option<String> {
        self.visible_devices()
            .get(self.selected)
            .map(|device| device_key(device))
    }

    fn reselect(&mut self, selected: Option<&str>) {
        let devices = self.visible_devices();
        self.selected = selected
            .and_then(|key| devices.iter().position(|device| device_key(device) == key))
            .unwrap_or_else(|| self.selected.min(devices.len().saturating_sub(1)));
        self.update_controls();
    }

    #[cfg(test)]
    pub fn open(&mut self, tx: &mut Step<'_>) {
        self.open_at(tx, None);
    }

    pub fn open_at(&mut self, tx: &mut Step<'_>, click: Option<device_switcher_types::ClickPoint>) {
        self.problem = None;
        self.shown = true;
        for slot in &mut self.controls {
            if let Some(cancelled) = slot.external_cancelled.take() {
                cancelled.store(true, Ordering::Relaxed);
            }
            slot.external_volume = Control::Unavailable;
            slot.external_muted = Control::Unavailable;
            slot.external_attempted = false;
            slot.volume_previewing = false;
            slot.volume_revision.fetch_add(1, Ordering::Relaxed);
            slot.mute_revision.fetch_add(1, Ordering::Relaxed);
        }
        if self.desktop.live {
            if self.priorities.hardware_keys
                && let Some(keys) = &self.media_keys
            {
                keys.recheck_trust();
                if self.key_access == KeyAccess::Needed {
                    let deadline = tx.frame.now + 1.0;
                    self.key_trust_deadline = Some(deadline);
                    tx.ui.push(UiEffect::WakeAt(deadline));
                }
            }
            self.refresh();
        }
        self.select_active_output();
        self.focus_audio(tx, false);
        self.update_controls();
        if self.priorities.displays_open {
            self.displays.start();
        }
        self.window(Window::Open(click));
    }

    pub fn screens_reconfigured(&mut self) {
        if self.shown {
            self.window(Window::Reposition);
        }
    }

    fn select_active_output(&mut self) {
        self.selected = self
            .visible_devices()
            .iter()
            .position(|device| device.direction == Direction::Output && device.active)
            .unwrap_or_default();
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
        self.shortcuts_open = false;
        self.show_shortcuts = false;
        self.shortcut_deadline = None;
        self.pending_selection = None;
        self.bluetooth.clear_failures();
        self.drop_target = None;
        self.window(Window::Hide);
    }

    fn window(&mut self, window: Window) {
        match self.desktop.perform(Effect::Window(window)) {
            Ok(receipt) if !matches!(window, Window::Hide) => self.max_height = receipt.height,
            Err(error) => self.problem = Some(error),
            _ => {}
        }
    }

    pub fn priority_error(&self) -> Option<&str> {
        self.desktop.file.load_error()
    }

    fn focus_audio(&self, tx: &mut Step<'_>, visible: bool) {
        if self.priorities.audio_open {
            tx.ui.push(UiEffect::Focus(DEVICE_LIST.into(), visible));
        } else {
            tx.ui.push(UiEffect::Focus(AUDIO_HEADER.into(), visible));
        }
    }

    pub fn toggle_audio(&mut self, tx: &mut Step<'_>) {
        self.priorities.audio_open = !self.priorities.audio_open;
        self.save_section_preferences();
        self.focus_audio(tx, true);
    }

    pub fn toggle_displays(&mut self, tx: &mut Step<'_>) {
        self.priorities.displays_open = !self.priorities.displays_open;
        self.save_section_preferences();
        if self.priorities.displays_open {
            self.displays.start();
        } else {
            self.displays.stop();
        }
        tx.ui.push(UiEffect::Focus(displays::HEADER.into(), true));
    }

    fn save_section_preferences(&mut self) {
        if self.desktop.file.allows_automatic_save()
            && let Err(error) = self
                .desktop
                .perform(Effect::SavePriorities(&self.priorities))
        {
            self.problem = Some(error);
        }
    }

    fn move_selection(&mut self, delta: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.visible_devices().len().saturating_sub(1));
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

    fn reorder(&mut self, delta: isize, tx: &mut Step<'_>) {
        if let Some(destination) = self.selected.checked_add_signed(delta) {
            self.move_priority(self.selected, destination, tx);
        }
    }

    pub fn drag_priority(
        &mut self,
        source: &str,
        target: Option<&str>,
        finished: bool,
        tx: &mut Step<'_>,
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
        } else {
            self.drop_target = Some((target.to_owned(), from < to));
        }
    }

    pub fn move_device_priority(&mut self, key: &str, delta: isize, tx: &mut Step<'_>) {
        if let Some(from) = self
            .visible_devices()
            .iter()
            .position(|device| device_key(device) == key)
            && let Some(to) = from.checked_add_signed(delta)
        {
            self.move_priority(from, to, tx);
        }
    }

    fn move_priority(&mut self, from: usize, to: usize, tx: &mut Step<'_>) {
        let devices = self.visible_devices();
        let (Some(source), Some(target)) = (devices.get(from), devices.get(to)) else {
            return;
        };
        if source.direction != target.direction || from == to {
            return;
        }
        let key = device_key(source);
        let direction = source.direction;
        let mut priorities = self.priorities.clone();
        priorities.move_group(
            &self.devices,
            direction,
            devices[from.min(to)..=from.max(to)].iter().copied(),
            from < to,
        );
        if self.save(priorities) {
            self.priorities.sort(&mut self.devices);
            self.apply_priority(direction);
            self.reselect(Some(&key));
            tx.ui.push(UiEffect::Animate(Motion::Priority));
        }
    }

    pub fn toggle_automatic(&mut self) {
        let selected = self.selected_key();
        let mut priorities = self.priorities.clone();
        priorities.automatic = !priorities.automatic;
        let enabled = priorities.automatic;
        if self.save(priorities) && enabled {
            self.apply_priorities();
            self.reselect(selected.as_deref());
        }
    }

    fn apply_priorities(&mut self) {
        self.apply_priority(Direction::Output);
        self.apply_priority(Direction::Input);
    }

    fn apply_priority(&mut self, direction: Direction) {
        if !self.priorities.automatic
            && !self
                .controlled_device(direction)
                .is_some_and(|device| self.lid_blocks(device))
        {
            return;
        }
        let Some(device) = self.devices.iter().find(|device| {
            device.direction == direction
                && self.can_select(device)
                && !self.priorities.is_hidden(device)
        }) else {
            return;
        };
        if device.active {
            return;
        }
        let result = self.desktop.perform(Effect::SelectDefault(device));
        if let Some(id) = self.desktop.default_device_id(direction) {
            self.mark_active(id, direction);
        }
        if let Err(error) = result {
            self.problem = Some(error);
        }
    }

    pub fn lid_blocks(&self, device: &Device) -> bool {
        self.priorities.skip_closed_lid_mic
            && self.lid_closed
            && device.built_in
            && device.direction == Direction::Input
    }

    pub fn can_select(&self, device: &Device) -> bool {
        device.available && device.can_be_default && !self.lid_blocks(device)
    }

    fn mark_active(&mut self, id: u32, direction: Direction) {
        for device in self
            .devices
            .iter_mut()
            .filter(|device| device.direction == direction)
        {
            device.active = device.available && device.id == id;
        }
        if direction == Direction::Output {
            self.sync_tray();
        }
    }

    pub fn toggle_settings(&mut self, tx: &mut Step<'_>) {
        self.settings_open = !self.settings_open;
        tx.ui.push(UiEffect::Animate(Motion::Standard));
        tx.ui
            .push(UiEffect::Focus("settings".into(), tx.frame.by_keys));
    }

    pub fn toggle_compact_rows(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.compact_rows = !priorities.compact_rows;
        self.save(priorities);
    }

    pub fn set_menu_bar_icon(&mut self, mode: MenuBarIcon) {
        let mut priorities = self.priorities.clone();
        priorities.menu_bar_icon = mode;
        if self.save(priorities) {
            self.sync_tray();
        }
    }

    pub fn set_larger_text(&mut self, large: bool) {
        let mut priorities = self.priorities.clone();
        priorities.larger_text = large;
        self.save(priorities);
    }

    pub fn toggle_skip_closed_lid_mic(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.skip_closed_lid_mic = !priorities.skip_closed_lid_mic;
        if self.save(priorities) {
            self.update_lid(if self.desktop.live {
                device_switcher_display::lid_is_closed()
            } else {
                self.lid_closed
            });
        }
    }

    fn update_lid(&mut self, closed: bool) {
        let selected = self.selected_key();
        self.lid_closed = closed;
        self.apply_priority(Direction::Input);
        self.reselect(selected.as_deref());
    }

    pub fn toggle_bluetooth_disconnection(&mut self) {
        let mut priorities = self.priorities.clone();
        priorities.bluetooth_disconnection = !priorities.bluetooth_disconnection;
        self.save(priorities);
    }

    pub fn connect_media_keys(&mut self, handle: media_keys::Handle) {
        if self.desktop.live {
            if !handle.set_wanted(self.priorities.hardware_keys, false)
                && self.priorities.hardware_keys
            {
                self.key_access = KeyAccess::Failed(media_keys::TAP_ERROR.to_owned());
            }
            self.media_keys = Some(handle);
        }
    }

    pub fn toggle_hardware_keys(&mut self) {
        let mut priorities = self.priorities.clone();
        let on = !priorities.hardware_keys;
        priorities.hardware_keys = on;
        if let Err(error) = self.save_priorities(priorities) {
            self.problem = Some(error);
            return;
        }
        self.key_access = if !on {
            KeyAccess::Off
        } else if self.desktop.live {
            if self
                .media_keys
                .as_ref()
                .is_some_and(|keys| keys.set_wanted(true, true))
            {
                KeyAccess::Off
            } else {
                KeyAccess::Failed(media_keys::TAP_ERROR.to_owned())
            }
        } else if self.fixture_trusted {
            KeyAccess::Active
        } else {
            KeyAccess::Needed
        };
        if !on
            && self.desktop.live
            && let Some(keys) = &self.media_keys
        {
            keys.set_wanted(false, false);
        }
    }

    pub fn allow_hardware_keys(&mut self, tx: &mut Step<'_>) {
        if self.priorities.hardware_keys && self.key_access == KeyAccess::Needed {
            if self.desktop.live {
                if !self
                    .media_keys
                    .as_ref()
                    .is_some_and(media_keys::Handle::allow)
                {
                    self.key_access =
                        KeyAccess::Failed("Could not open Accessibility settings".to_owned());
                }
            } else {
                let deadline = tx.frame.now + 0.3;
                self.fixture_trust_deadline = Some(deadline);
                tx.ui.push(UiEffect::WakeAt(deadline));
            }
        }
    }

    pub fn media_keys_status(&mut self, access: KeyAccess, tx: &mut Step<'_>) -> bool {
        if !self.priorities.hardware_keys || self.key_access == access {
            return false;
        }
        self.key_access = access;
        self.key_trust_deadline = None;
        if self.shown && self.key_access == KeyAccess::Needed {
            let deadline = tx.frame.now + 1.0;
            self.key_trust_deadline = Some(deadline);
            tx.ui.push(UiEffect::WakeAt(deadline));
        }
        true
    }

    pub fn media_key_applied(&mut self, outcome: Outcome) -> bool {
        match outcome {
            Outcome::Volume {
                device,
                uid,
                volume,
                muted,
            } => {
                let slot = &mut self.controls[control_index(Direction::Output)];
                if !self.shown
                    || !slot
                        .device
                        .as_ref()
                        .is_some_and(|(id, current)| *id == device && *current == uid)
                    || slot.volume_previewing
                    || slot.volume_writes_pending != 0
                    || slot.mute_writes_pending != 0
                    || slot.requested_volume.is_some()
                {
                    return false;
                }
                slot.volume_revision.fetch_add(1, Ordering::Relaxed);
                slot.controls.volume = Control::available(volume);
                slot.external_volume = slot.controls.volume;
                if let Some(muted) = muted {
                    slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                    slot.controls.muted = Control::Known(muted);
                    slot.external_muted = slot.controls.muted;
                }
                true
            }
            Outcome::Brightness { uuid, level } => self.displays.key_applied(&uuid, level),
            Outcome::Failed {
                brightness,
                message,
            } => {
                let issue = if brightness {
                    &mut self.displays.issue
                } else {
                    &mut self.problem
                };
                let changed = issue.as_ref() != Some(&message);
                *issue = Some(message);
                changed
            }
        }
    }

    pub fn toggle_visibility_options(&mut self, tx: &mut Step<'_>) {
        self.visibility_open = !self.visibility_open;
        tx.ui.push(UiEffect::Animate(Motion::Standard));
    }

    pub fn toggle_device_visibility(&mut self, key: &str) {
        let Some(device) = self.devices.iter().find(|device| device_key(device) == key) else {
            return;
        };
        let selected = self.selected_key();
        let direction = device.direction;
        let mut priorities = self.priorities.clone();
        priorities.toggle_hidden(device);
        if self.save(priorities) {
            self.apply_priority(direction);
            self.reselect(selected.as_deref());
        }
    }

    pub fn connect_tray(&mut self, tray: Weak<Tray>) {
        self.desktop.connect_tray(tray);
        self.sync_tray();
    }

    fn tray_effect(&self) -> Effect<'static> {
        let output = self.controlled_device(Direction::Output);
        Effect::SetTray(
            tray_glyph(self.priorities.menu_bar_icon, output),
            tray_label(output),
        )
    }

    fn sync_tray(&mut self) {
        if let Err(error) = self.desktop.perform(self.tray_effect()) {
            self.problem = Some(error);
        }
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

    fn alert_effect(&self) -> Effect<'static> {
        let bits = [
            (self.priorities.notify_input, MIC_ALERT),
            (self.priorities.notify_output, OUTPUT_ALERT),
            (self.priorities.stereo_hfp, STEREO_HFP),
        ]
        .into_iter()
        .filter_map(|(enabled, bit)| enabled.then_some(bit))
        .fold(0, |bits, bit| bits | bit);
        Effect::SetAlerts(bits)
    }

    fn publish_alerts(&mut self) {
        if let Err(error) = self.desktop.perform(self.alert_effect()) {
            self.problem = Some(error);
        }
    }

    fn save(&mut self, priorities: Priorities) -> bool {
        if let Err(error) = self.save_priorities(priorities) {
            self.problem = Some(error);
            return false;
        }
        self.problem = None;
        true
    }

    fn save_priorities(&mut self, priorities: Priorities) -> Result<(), String> {
        self.desktop.perform(Effect::SavePriorities(&priorities))?;
        self.priorities = priorities;
        self.publish_alerts();
        Ok(())
    }

    pub fn select_device(&mut self, key: &str) {
        self.pending_selection = None;
        if let Some(index) = self
            .visible_devices()
            .iter()
            .position(|device| device_key(device) == key)
        {
            self.selected = index;
        }
    }

    pub fn select_after_click(&mut self, key: &str, tx: &mut Step<'_>) {
        if !tx.frame.pointer {
            self.select_device(key);
            tx.ui.push(UiEffect::Focus(key.into(), tx.frame.by_keys));
        } else {
            tx.ui.push(UiEffect::Focus(DEVICE_LIST.into(), false));
            // Rune also dispatches a single press for each half of a double-click.
            let deadline = tx.frame.now + self.double_click_interval;
            self.pending_selection = Some((key.to_owned(), deadline));
            tx.ui.push(UiEffect::WakeAt(deadline));
        }
    }

    pub fn cancel_click_selection(&mut self, key: &str) {
        if self
            .pending_selection
            .as_ref()
            .is_some_and(|(pending, _)| pending == key)
        {
            self.pending_selection = None;
        }
    }

    pub fn cancel_pending_selection(&mut self) {
        self.pending_selection = None;
    }

    pub fn double_click(&mut self, key: &str, tx: &mut Step<'_>) {
        self.cancel_click_selection(key);
        self.set_bluetooth_connection(key, true, tx);
    }

    pub fn modifiers(&mut self, mods: Mods, tx: &mut Step<'_>) {
        if mods.cmd {
            self.cancel_pending_selection();
            if !self.show_shortcuts && self.shortcut_deadline.is_none() {
                let deadline = tx.frame.now + 0.3;
                self.shortcut_deadline = Some(deadline);
                tx.ui.push(UiEffect::WakeAt(deadline));
            }
        } else {
            self.shortcut_deadline = None;
            self.show_shortcuts = false;
            tx.ui.push(UiEffect::Instant);
        }
    }

    pub fn poll(&mut self, now: f64, tx: &mut Step<'_>) -> bool {
        let mut changed = false;
        if self.desktop.live {
            if self.shown
                && self.priorities.hardware_keys
                && self.key_access == KeyAccess::Needed
                && self
                    .key_trust_deadline
                    .is_none_or(|deadline| now >= deadline)
                && let Some(keys) = &self.media_keys
            {
                keys.recheck_trust();
                self.key_trust_deadline = Some(now + 1.0);
                tx.ui.push(UiEffect::WakeAt(now + 1.0));
            }
        } else if self
            .fixture_trust_deadline
            .is_some_and(|deadline| now >= deadline)
        {
            self.fixture_trust_deadline = None;
            self.fixture_trusted = true;
            if self.priorities.hardware_keys {
                self.key_access = KeyAccess::Active;
                changed = true;
            }
        }
        if self
            .shortcut_deadline
            .is_some_and(|deadline| now >= deadline)
        {
            self.shortcut_deadline = None;
            self.show_shortcuts = true;
            tx.ui.push(UiEffect::Animate(Motion::Standard));
            changed = true;
        }
        if self
            .pending_selection
            .as_ref()
            .is_some_and(|(_, deadline)| now >= *deadline)
            && let Some((key, _)) = self.pending_selection.take()
        {
            self.select_device(&key);
            changed = true;
        }
        let mut index = 0;
        while index < self.fixture_connections.len() {
            if now < self.fixture_connections[index].2 {
                index += 1;
                continue;
            }
            let (address, request, _) = self.fixture_connections.remove(index);
            self.complete_fixture_connection(&address, request);
            changed = true;
        }
        changed
    }

    fn choose(&mut self, tx: &mut Step<'_>) {
        let devices = self.visible_devices();
        let Some(device) = devices.get(self.selected) else {
            return;
        };
        if !device.available {
            self.set_bluetooth_connection(&device_key(device), true, tx);
            return;
        }
        if !self.can_select(device) || self.priorities.automatic {
            return;
        }
        let (id, direction, key) = (device.id, device.direction, device_key(device));
        let device = (*device).clone();
        if let Err(error) = self.desktop.perform(Effect::SelectDefault(&device)) {
            self.problem = Some(error);
            return;
        }
        if self.desktop.live {
            self.dismiss();
            self.refresh();
        } else {
            self.mark_active(id, direction);
            self.reselect(Some(&key));
        }
    }

    pub fn set_bluetooth_connection(&mut self, key: &str, connect: bool, tx: &mut Step<'_>) {
        let Some(device) = self.devices.iter().find(|device| device_key(device) == key) else {
            return;
        };
        if !device.bluetooth
            || device.available == connect
            || (connect && self.lid_blocks(device))
            || (!connect && !self.priorities.bluetooth_disconnection)
        {
            return;
        }
        let Some(address) = audio::address_from_audio_uid(&device.uid) else {
            return;
        };
        let action = if connect {
            Action::Connect(device.direction)
        } else {
            Action::Disconnect
        };
        let Some(request) = self.bluetooth.start(address.clone(), action) else {
            return;
        };
        match self.desktop.perform(Effect::Bluetooth {
            address,
            request,
            now: tx.frame.now,
        }) {
            Ok(receipt) => {
                if let Some((address, request, deadline)) = receipt.connection_due {
                    self.fixture_connections.push((address, request, deadline));
                    tx.ui.push(UiEffect::WakeAt(deadline));
                }
            }
            Err(error) => self.problem = Some(error),
        }
    }

    fn complete_fixture_connection(&mut self, address: &str, request: Request) {
        let connected = matches!(request.action, Action::Connect(_));
        let mut devices = self.devices.clone();
        for route in &mut devices {
            if audio::address_from_audio_uid(&route.uid).as_deref() == Some(address) {
                route.available = connected;
                route.can_be_default = connected;
                route.active &= connected;
            }
        }
        self.update_devices(devices);
    }

    fn fixture_external_default(&mut self) {
        let mut devices = self.devices.clone();
        let mut outputs = devices
            .iter_mut()
            .filter(|device| device.direction == Direction::Output);
        let Some(external) = outputs.rfind(|device| device.available && !device.active) else {
            return;
        };
        let external_id = external.id;
        for device in devices
            .iter_mut()
            .filter(|device| device.direction == Direction::Output)
        {
            device.active = device.id == external_id;
        }
        self.update_devices(devices);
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
                slot.external_volume = Control::Unavailable;
                slot.external_muted = Control::Unavailable;
                slot.external_attempted = false;
                slot.external_writer = None;
                slot.volume_previewing = false;
                slot.volume_writes_pending = 0;
                slot.requested_volume = None;
                slot.mute_writes_pending = 0;
                slot.volume_revision.fetch_add(1, Ordering::Relaxed);
                slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                slot.controls = if !self.desktop.live && device.is_some() {
                    audio::Controls {
                        volume: Control::Known(0.65),
                        muted: Control::Known(false),
                    }
                } else {
                    audio::Controls::default()
                };
            }
            if self.desktop.live
                && let Some(device) = device.as_ref()
            {
                let native = audio::native_controls(device);
                let local_volume = (slot.volume_previewing || slot.volume_writes_pending > 0)
                    .then_some(slot.controls.volume);
                let local_muted = (slot.mute_writes_pending > 0).then_some(slot.controls.muted);
                slot.controls = native;
                if let Some(local_volume) = local_volume {
                    slot.controls.volume = local_volume;
                } else if native.volume.is_available() {
                    slot.external_volume = Control::Unavailable;
                } else if direction == Direction::Output {
                    slot.controls.volume = slot.external_volume;
                }
                if let Some(local_muted) = local_muted {
                    slot.controls.muted = local_muted;
                } else if native.muted.is_available() {
                    slot.external_muted = Control::Unavailable;
                } else if direction == Direction::Output {
                    slot.controls.muted = slot.external_muted;
                }
                if self.shown
                    && slot.watcher.is_none()
                    && (native.volume.is_available() || native.muted.is_available())
                    && let Some(handle) = self.desktop.handle.clone()
                {
                    slot.watcher = audio::watch_controls(device, native, move || {
                        handle.report(Report::ControlsChanged);
                    })
                    .ok();
                }
                if self.shown
                    && direction == Direction::Output
                    && (!native.volume.is_available() || !native.muted.is_available())
                    && !slot.external_attempted
                    && let Some(handle) = self.desktop.handle.clone()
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
        let level = self
            .controls(direction)
            .volume
            .value()
            .unwrap_or(media_keys::INITIAL_VOLUME);
        self.set_volume(direction, level + delta);
    }

    pub fn set_volume(&mut self, direction: Direction, value: f32) {
        let value = value.clamp(0.0, 1.0);
        let current = self.controls(direction).volume;
        if !current.is_available() || !value.is_finite() || current == Control::Known(value) {
            return;
        }
        let slot = &mut self.controls[control_index(direction)];
        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
        slot.controls.volume = Control::Known(value);
        self.commit_volume(direction, value, current);
    }

    pub fn drag_volume(&mut self, direction: Direction, value: f32) {
        self.controls[control_index(direction)].volume_previewing = true;
        self.set_volume(direction, value);
    }

    pub fn finish_drag_volume(&mut self, direction: Direction, value: f32) {
        let slot = &mut self.controls[control_index(direction)];
        slot.volume_previewing = false;
        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
        self.set_volume(direction, value);
    }

    fn commit_volume(&mut self, direction: Direction, value: f32, original: Control<f32>) {
        if !self.desktop.live {
            return;
        }
        let Some(device) = self.controlled_device(direction).cloned() else {
            return;
        };
        let uses_external = direction == Direction::Output
            && !audio::native_controls(&device).volume.is_available();
        if uses_external {
            let Some(handle) = self.desktop.handle.clone() else {
                self.controls[control_index(direction)].controls.volume = original;
                return;
            };
            let identity = (device.id, device.uid.clone());
            let slot = &mut self.controls[control_index(direction)];
            if slot.volume_writes_pending > 0 {
                slot.requested_volume = Some(value);
                return;
            }
            let writer = slot
                .external_writer
                .get_or_insert_with(|| start_external_writer(handle, device, identity));
            if writer
                .send(ExternalWrite::Volume { value, original })
                .is_err()
            {
                slot.external_writer = None;
                slot.controls.volume = if slot.external_volume.is_available() {
                    slot.external_volume
                } else {
                    original
                };
                self.problem = Some("Output volume control stopped responding".to_owned());
            } else {
                slot.volume_writes_pending = slot.volume_writes_pending.saturating_add(1);
            }
        } else {
            self.problem = audio::set_volume(&device, value).err();
            if self.problem.is_some() {
                self.controls[control_index(direction)].controls.volume = original;
            }
            self.update_controls();
        }
    }

    pub fn toggle_mute(&mut self, direction: Direction) {
        let muted = self.controls(direction).muted;
        if !muted.is_available() {
            return;
        }
        let next = !muted.value().unwrap_or(false);
        if !self.desktop.live {
            self.controls[control_index(direction)].controls.muted = Control::Known(next);
        } else if let Some(device) = self.controlled_device(direction).cloned() {
            if direction == Direction::Output
                && !audio::native_controls(&device).muted.is_available()
            {
                let Some(handle) = self.desktop.handle.clone() else {
                    return;
                };
                let identity = (device.id, device.uid.clone());
                let slot = &mut self.controls[control_index(direction)];
                slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                slot.controls.muted = Control::Known(next);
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
                    slot.controls.muted = if slot.external_muted.is_available() {
                        slot.external_muted
                    } else {
                        muted
                    };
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

    pub fn device_list_key(&mut self, event: &KeyInput, tx: &mut Step<'_>) -> bool {
        if !self.priorities.audio_open
            || !matches!(
                event.key,
                Key::Enter | Key::Up | Key::Down | Key::Left | Key::Right | Key::Command('j' | 'k')
            )
            || !tx.frame.focused.is_some_and(|key| {
                key == DEVICE_LIST || self.devices.iter().any(|device| device_key(device) == key)
            })
        {
            return false;
        }
        if let Some((key, _)) = self.pending_selection.take() {
            self.select_device(&key);
        }
        match event.key {
            Key::Left | Key::Right if !event.mods.cmd => {
                let direction = if event.key == Key::Left {
                    Direction::Output
                } else {
                    Direction::Input
                };
                self.select_direction(direction);
                tx.ui.push(UiEffect::Focus(DEVICE_LIST.into(), true));
                if let Some(key) = self.selected_key() {
                    tx.ui.push(UiEffect::ScrollIntoView(key));
                }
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
                tx.ui.push(UiEffect::Focus(DEVICE_LIST.into(), true));
                if let Some(key) = self.selected_key() {
                    tx.ui.push(UiEffect::ScrollIntoView(key));
                }
            }
            Key::Enter => {
                if !tx.frame.repeat {
                    self.choose(tx);
                }
            }
            _ => return false,
        }
        true
    }

    pub fn key(&mut self, event: &KeyInput, tx: &mut Step<'_>) -> bool {
        if !self.desktop.live
            && let Some(key) = fixture_media_key(&event.key)
        {
            let phase = if tx.frame.repeat {
                Phase::Repeat
            } else {
                Phase::Down
            };
            return self.simulate_media_key(key, phase, event.mods);
        }
        match event.key {
            Key::Function(8) if !self.desktop.live && !tx.frame.repeat => {
                self.fixture_external_default()
            }
            Key::Function(9) if !self.desktop.live && !tx.frame.repeat => {
                self.update_lid(!self.lid_closed);
            }
            Key::Function(10) if !self.desktop.live && !tx.frame.repeat => {
                let held = self.show_shortcuts || self.shortcut_deadline.is_some();
                self.modifiers(
                    Mods {
                        cmd: !held,
                        ..Mods::default()
                    },
                    tx,
                );
            }
            Key::Command('m') if !tx.frame.repeat => self.toggle_mute(Direction::Output),
            Key::Command('-') => self.adjust_volume(Direction::Output, -0.05),
            Key::Command('=') => self.adjust_volume(Direction::Output, 0.05),
            Key::Command('[') if self.priorities.displays_open => {
                self.displays.adjust_selected(-0.05)
            }
            Key::Command(']') if self.priorities.displays_open => {
                self.displays.adjust_selected(0.05)
            }
            Key::Command('i') if !tx.frame.repeat => self.toggle_input_alert(),
            Key::Command('o') if !tx.frame.repeat => self.toggle_output_alert(),
            Key::Escape if self.settings_open => {
                self.settings_open = false;
                self.focus_audio(tx, true);
            }
            Key::Escape => self.dismiss(),
            Key::Command(',') if !tx.frame.repeat => self.toggle_settings(tx),
            Key::Command('t') if !tx.frame.repeat => self.toggle_automatic(),
            Key::Command('q') => tx.ui.push(UiEffect::Quit),
            _ => return false,
        }
        true
    }

    pub fn fixture_key_up(&mut self, event: &KeyInput, _: &mut Step<'_>) -> bool {
        !self.desktop.live
            && fixture_media_key(&event.key)
                .is_some_and(|key| self.simulate_media_key(key, Phase::Up, event.mods))
    }

    fn simulate_media_key(&mut self, key: MediaKey, phase: Phase, mods: Mods) -> bool {
        let controls = self.controls(Direction::Output);
        let device = self
            .controlled_device(Direction::Output)
            .filter(|device| device.uid == FIXTURE_DDC_OUTPUT)
            .cloned();
        let gate = (self.priorities.hardware_keys && self.fixture_trusted).then(|| Gate {
            displays: FIXTURE_DISPLAYS.iter().map(|(id, _)| *id).collect(),
            main_display: FIXTURE_DISPLAYS[0].0,
            ..device.as_ref().map_or_else(Gate::default, |device| {
                Gate::audio(device.id, controls.volume, controls.muted)
            })
        });
        let step = match mods {
            Mods { cmd: true, .. }
            | Mods { ctrl: true, .. }
            | Mods { logo: true, .. }
            | Mods {
                alt: true,
                shift: false,
                ..
            } => None,
            Mods {
                alt: true,
                shift: true,
                ..
            } => Some(policy::Step::Fine),
            _ => Some(policy::Step::Coarse),
        };
        match policy::decide(
            key,
            phase,
            step,
            None,
            gate.as_ref(),
            false,
            &mut self.fixture_latch,
        ) {
            Verdict::Pass => false,
            Verdict::Swallow => true,
            Verdict::Act(action) => {
                let outcome = match action {
                    policy::Action::Volume { up, step, .. } => {
                        device.map(|device| Outcome::Volume {
                            device: device.id,
                            uid: device.uid,
                            volume: Some(policy::next_level(
                                controls
                                    .volume
                                    .value()
                                    .unwrap_or(media_keys::INITIAL_VOLUME),
                                up,
                                step,
                            )),
                            muted: controls.muted.value().map(|_| false),
                        })
                    }
                    policy::Action::ToggleMute { .. } => device.map(|device| Outcome::Volume {
                        device: device.id,
                        uid: device.uid,
                        volume: controls.volume.value(),
                        muted: Some(!controls.muted.value().unwrap_or(false)),
                    }),
                    policy::Action::Brightness { display, up, step } => FIXTURE_DISPLAYS
                        .iter()
                        .find(|(id, _)| *id == display)
                        .and_then(|(_, uuid)| {
                            self.displays.level(uuid).map(|level| Outcome::Brightness {
                                uuid: (*uuid).to_owned(),
                                level: policy::next_level(level, up, step),
                            })
                        }),
                };
                if let Some(outcome) = outcome {
                    self.media_key_applied(outcome);
                }
                true
            }
        }
    }
}

fn fixture_media_key(key: &Key) -> Option<MediaKey> {
    match key {
        Key::Function(3) => Some(MediaKey::BrightnessDown),
        Key::Function(4) => Some(MediaKey::BrightnessUp),
        Key::Function(5) => Some(MediaKey::VolumeDown),
        Key::Function(6) => Some(MediaKey::VolumeUp),
        Key::Function(7) => Some(MediaKey::Mute),
        _ => None,
    }
}

pub fn device_key(device: &Device) -> String {
    format!(
        "device-{}-{}",
        device.direction.label(),
        priority_uid(&device.uid)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disclosure_and_priority_emit_their_ui_effects() {
        let mut picker = Picker::preview();
        let (_, ui) = picker.dispatch(Msg::ToggleAudio, Frame::default());
        assert_eq!(ui, [UiEffect::Focus(AUDIO_HEADER.into(), true)]);
        let (_, ui) = picker.dispatch(Msg::ToggleAudio, Frame::default());
        assert_eq!(ui, [UiEffect::Focus(DEVICE_LIST.into(), true)]);
        let (_, ui) = picker.dispatch(
            Msg::MovePriority("device-Output-AirPods Pro".into(), 1),
            Frame::default(),
        );
        assert_eq!(ui, [UiEffect::Animate(Motion::Priority)]);
        let mut step = Step::default();
        picker.focus_audio(&mut step, false);
        assert_eq!(step.ui, [UiEffect::Focus(DEVICE_LIST.into(), false)]);
    }

    #[test]
    fn window_and_preference_commands_keep_their_order() {
        let mut picker = Picker::preview();
        picker.desktop.performed.clear();
        picker.open(&mut Step::default());
        picker.screens_reconfigured();
        picker.toggle_input_alert();
        picker.sync_tray();
        picker.dismiss();
        assert_eq!(
            picker.desktop.performed,
            ["open", "place", "save", "alerts", "tray", "hide"]
        );
    }

    #[test]
    fn manual_selection_and_bluetooth_emit_platform_commands() {
        let mut picker = Picker::preview();
        picker.preview_bluetooth();
        picker.select_device("device-Output-MacBook Pro Speakers");
        picker.desktop.performed.clear();
        let mut step = Step::default();
        picker.choose(&mut step);
        assert!(picker.desktop.performed.contains(&"select"));
        picker.set_bluetooth_connection(
            "device-Output-Bluetooth:08-00-27-10-20-30",
            true,
            &mut step,
        );
        assert_eq!(picker.desktop.performed.last(), Some(&"bluetooth"));
        assert_eq!(step.ui, [UiEffect::WakeAt(0.45)]);
    }

    #[test]
    fn disclosure_toggles_survive_reopening_and_reloading() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        let mut picker = Picker::with_priorities(Ok(path.clone()));
        let mut tx = Step::default();
        picker.open(&mut tx);
        picker.toggle_audio(&mut tx);
        let saved = Priorities::load(&path).unwrap();
        assert!(!saved.audio_open);
        assert!(!saved.displays_open);
        picker.toggle_displays(&mut tx);
        picker.dismiss();
        picker.open(&mut tx);
        assert!(!picker.priorities.audio_open);
        assert!(picker.priorities.displays_open);

        let mut restarted = Picker::with_priorities(Ok(path));
        restarted.open(&mut tx);
        assert!(!restarted.priorities.audio_open);
        assert!(restarted.priorities.displays_open);
    }

    #[test]
    fn a_failed_disclosure_save_keeps_the_new_state_in_memory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        let mut picker = Picker::with_priorities(Ok(path.clone()));
        std::fs::create_dir(path).unwrap();
        picker.toggle_audio(&mut Step::default());
        assert!(!picker.priorities.audio_open);
        assert!(picker.problem.is_some());
    }

    #[test]
    fn tray_follows_the_active_output_and_saved_mode() {
        use crate::device_kind::DeviceKind;
        let mut picker = Picker::preview();
        let glyph = |p: &Picker| {
            tray_glyph(
                p.priorities.menu_bar_icon,
                p.controlled_device(Direction::Output),
            )
        };
        assert_eq!(glyph(&picker), TrayGlyph::Kind(DeviceKind::Earbuds));
        let speakers = picker
            .devices
            .iter()
            .find(|d| d.name == "MacBook Pro Speakers")
            .unwrap()
            .id;
        picker.mark_active(speakers, Direction::Output);
        assert_eq!(glyph(&picker), TrayGlyph::Kind(DeviceKind::BuiltIn));
        picker.set_menu_bar_icon(MenuBarIcon::Fixed);
        assert_eq!(glyph(&picker), TrayGlyph::Mark);
        picker.sync_tray();
        assert!(matches!(
            picker.tray_effect(),
            Effect::SetTray(TrayGlyph::Mark, _)
        ));
        assert!(matches!(
            picker.alert_effect(),
            Effect::SetAlerts(MIC_ALERT)
        ));
        assert!(picker.problem.is_none());
    }

    #[test]
    fn hardware_key_toggle_persists_without_clearing_audio_errors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        let mut picker = Picker::with_priorities(Ok(path.clone()));
        picker.problem = Some("Audio issue".into());
        picker.toggle_hardware_keys();
        assert!(Priorities::load(&path).unwrap().hardware_keys);
        assert_eq!(picker.key_access, KeyAccess::Needed);
        assert_eq!(picker.problem.as_deref(), Some("Audio issue"));
        picker.toggle_hardware_keys();
        assert!(!Priorities::load(&path).unwrap().hardware_keys);
        assert_eq!(picker.key_access, KeyAccess::Off);
    }

    #[test]
    fn hardware_volume_does_not_replace_a_pending_drag() {
        let mut picker = Picker::preview();
        picker.fixture_external_default();
        let device = picker.controlled_device(Direction::Output).unwrap().clone();
        let outcome = || Outcome::Volume {
            device: device.id,
            uid: device.uid.clone(),
            volume: Some(0.75),
            muted: None,
        };
        let output = control_index(Direction::Output);
        picker.controls[output].volume_previewing = true;
        assert!(!picker.media_key_applied(outcome()));
        picker.controls[output].volume_previewing = false;
        picker.controls[output].requested_volume = Some(0.7);
        assert!(!picker.media_key_applied(outcome()));
        assert_eq!(
            picker.controls(Direction::Output).volume,
            Control::Known(0.65)
        );
        picker.controls[output].requested_volume = None;
        assert!(picker.media_key_applied(outcome()));
        assert_eq!(
            picker.controls(Direction::Output).volume,
            Control::Known(0.75)
        );
        assert_eq!(
            picker.controls(Direction::Output).muted,
            Control::Known(false)
        );
    }

    #[test]
    fn hardware_keys_control_ddc_audio_before_the_first_volume_read() {
        let mut picker = Picker::preview();
        picker.preview_unknown_ddc_volume();
        picker.priorities.hardware_keys = true;
        picker.fixture_trusted = true;

        assert!(picker.simulate_media_key(MediaKey::Mute, Phase::Down, Mods::default()));
        let controls = picker.controls(Direction::Output);
        assert_eq!(controls.muted, Control::Known(false));
        assert_eq!(controls.volume, Control::Unknown);

        assert!(picker.simulate_media_key(MediaKey::VolumeDown, Phase::Down, Mods::default()));
        assert_eq!(
            picker.controls(Direction::Output).volume,
            Control::Known(0.0)
        );
        assert!(picker.simulate_media_key(MediaKey::VolumeUp, Phase::Down, Mods::default()));
        assert_eq!(
            picker.controls(Direction::Output).volume,
            Control::Known(1.0 / 16.0)
        );
    }

    #[test]
    fn hardware_key_errors_follow_the_affected_control() {
        let mut picker = Picker::preview();
        assert!(picker.media_key_applied(Outcome::Failed {
            brightness: true,
            message: "Display issue".into()
        }));
        assert!(picker.media_key_applied(Outcome::Failed {
            brightness: false,
            message: "Audio issue".into()
        }));
        assert_eq!(picker.displays.issue.as_deref(), Some("Display issue"));
        assert_eq!(picker.problem.as_deref(), Some("Audio issue"));
        assert_eq!(picker.key_access, KeyAccess::Off);
    }

    #[test]
    fn fixture_access_grant_completes_on_poll() {
        let mut picker = Picker::preview();
        let mut tx = Step::default();
        picker.toggle_hardware_keys();
        picker.allow_hardware_keys(&mut tx);
        assert!(!picker.poll(0.2, &mut tx));
        assert_eq!(picker.key_access, KeyAccess::Needed);
        assert!(picker.poll(0.3, &mut tx));
        assert_eq!(picker.key_access, KeyAccess::Active);
    }

    #[test]
    fn open_preview_selects_the_in_use_output() {
        let picker = Picker::preview();
        let selected = picker.visible_devices()[picker.selected];
        assert_eq!(Some(selected), picker.controlled_device(Direction::Output));
        assert!(matches!(picker.row_state(selected), RowState::InUse));
    }

    #[test]
    fn row_states_keep_the_active_hidden_route_and_share_bluetooth_failures() {
        let mut picker = Picker::preview();
        picker.preview_states();
        let devices = picker.visible_devices();
        let output = picker.controlled_device(Direction::Output).unwrap();
        assert!(picker.is_hidden(output));
        assert!(devices.contains(&output));
        let mic = devices
            .iter()
            .find(|device| device.built_in && device.direction == Direction::Input)
            .unwrap();
        assert!(matches!(picker.row_state(mic), RowState::LidClosed));
        for device in devices.iter().filter(|device| device.name == "AirPods Max") {
            assert!(matches!(
                picker.row_state(device),
                RowState::Failed(Action::Connect(_), _)
            ));
        }
        let address = "08-00-27-10-20-31";
        picker
            .bluetooth
            .start(address.to_owned(), Action::Connect(Direction::Input))
            .unwrap();
        for device in picker
            .visible_devices()
            .iter()
            .filter(|device| device.name == "AirPods Max")
        {
            assert!(matches!(picker.row_state(device), RowState::Connecting));
        }
    }

    #[test]
    fn unreadable_priorities_survive_discovery_and_are_preserved_on_explicit_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        let original = br#"{"output":["speakers","headset"]"#;
        std::fs::write(&path, original).unwrap();
        let old_backup = dir.path().join("priorities.json.bad-1");
        std::fs::write(&old_backup, b"older backup").unwrap();
        let mut picker = Picker::with_priorities(Ok(path.clone()));
        picker.update_devices(Picker::preview().devices);
        picker.toggle_displays(&mut Step::default());
        assert!(picker.priorities.displays_open);
        assert!(picker.priority_error().is_some());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);

        picker.toggle_compact_rows();
        assert!(Priorities::load(&path).unwrap().compact_rows);
        assert!(picker.priority_error().is_none());
        assert_eq!(std::fs::read(&old_backup).unwrap(), b"older backup");
        assert_eq!(
            std::fs::read(dir.path().join("priorities.json.bad-2")).unwrap(),
            original
        );
        let saved = std::fs::read(&path).unwrap();
        let mut devices = picker.devices.clone();
        let headset = devices.iter_mut().find(|device| device.bluetooth).unwrap();
        headset.name = "Renamed headset".into();
        picker.update_devices(devices);
        assert_eq!(std::fs::read(&path).unwrap(), saved);
        picker.toggle_compact_rows();
        assert!(!Priorities::load(&path).unwrap().compact_rows);
        assert_eq!(dir.path().read_dir().unwrap().count(), 3);
    }

    #[test]
    fn failed_backup_preserves_the_load_error_and_leaves_settings_unmodified() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        std::fs::create_dir(&path).unwrap();
        let mut picker = Picker::with_priorities(Ok(path.clone()));
        picker.toggle_compact_rows();
        assert!(path.is_dir());
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
        assert!(!picker.priorities.compact_rows);
        assert!(picker.priority_error().is_some());
        assert!(picker.problem.is_some());
    }

    #[test]
    fn restores_first_available_output_when_system_selects_a_lower_priority() {
        let mut picker = Picker::preview();
        let (first_output, second_output) = {
            let mut outputs = picker
                .devices
                .iter()
                .filter(|device| device.direction == Direction::Output);
            (outputs.next().unwrap().id, outputs.next().unwrap().id)
        };
        let order = picker.devices.iter().map(device_key).collect::<Vec<_>>();
        picker.mark_active(second_output, Direction::Output);
        picker.toggle_automatic();
        assert_eq!(
            picker.controlled_device(Direction::Output).unwrap().id,
            first_output
        );
        assert!(picker.devices.iter().map(device_key).eq(order));
    }

    #[test]
    fn reconciles_both_defaults_and_keeps_manual_mode() {
        let mut picker = Picker::preview();
        let mut snapshot = picker.devices.clone();
        let input = snapshot
            .iter_mut()
            .find(|device| device.direction == Direction::Input && device.active)
            .unwrap();
        input.active = false;
        let input = snapshot
            .iter_mut()
            .rev()
            .find(|device| device.direction == Direction::Input)
            .unwrap();
        input.active = true;
        let output = snapshot
            .iter_mut()
            .find(|device| device.direction == Direction::Output && device.active)
            .unwrap();
        output.active = false;
        let output = snapshot
            .iter_mut()
            .rev()
            .find(|device| device.direction == Direction::Output)
            .unwrap();
        output.active = true;
        picker.update_devices(snapshot.clone());
        assert_eq!(picker.devices, snapshot);
        picker.priorities.automatic = true;
        picker.update_devices(snapshot);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );
        assert_eq!(
            picker.controlled_device(Direction::Output).unwrap().name,
            "AirPods Pro"
        );
        assert!(!picker.update_devices(picker.devices.clone()));
    }

    #[test]
    fn priority_skips_hidden_ineligible_and_closed_lid_rows_but_keeps_them_listed() {
        let mut picker = Picker::preview();
        picker.priorities.automatic = true;
        picker.priorities.skip_closed_lid_mic = true;
        picker.lid_closed = true;
        let mut devices = picker.devices.clone();
        let hidden = &devices[2];
        assert_eq!(hidden.name, "AirPods Pro");
        picker.priorities.toggle_hidden(hidden);
        let mut hex = devices[1].clone();
        hex.id = 50;
        hex.uid = "hex-virtual".to_owned();
        hex.name = "Hex Microphone".to_owned();
        hex.can_be_default = false;
        devices.push(hex);
        picker.update_devices(devices);
        assert!(
            picker
                .visible_devices()
                .iter()
                .any(|device| device.name == "Hex Microphone")
        );
        assert!(
            !picker
                .visible_devices()
                .iter()
                .any(|device| device.name == "AirPods Pro")
        );
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );
        assert_eq!(
            picker.controlled_device(Direction::Output).unwrap().name,
            "MacBook Pro Speakers"
        );
        assert_eq!(picker.devices()[1].name, "MacBook Pro Microphone");
        picker.update_lid(false);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );
    }

    #[test]
    fn closing_the_lid_skips_the_builtin_mic_without_automatic_switching() {
        let mut picker = Picker::preview();
        picker.toggle_skip_closed_lid_mic();
        picker.update_lid(true);
        assert!(!picker.priorities.automatic);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );

        let mic = "device-Input-MacBook Pro Microphone";
        picker.select_device(mic);
        let mut tx = Step::default();
        picker.choose(&mut tx);
        picker.double_click(mic, &mut tx);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );

        picker.update_lid(false);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );
    }

    #[test]
    fn closed_lid_keeps_the_builtin_mic_until_an_eligible_input_is_available() {
        let mut picker = Picker::preview();
        let interface = picker
            .devices
            .iter_mut()
            .find(|device| device.name == "USB Audio Interface")
            .unwrap();
        picker.priorities.toggle_hidden(interface);
        interface.can_be_default = false;
        picker.toggle_skip_closed_lid_mic();
        picker.update_lid(true);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );

        let mut devices = picker.devices.clone();
        let interface = devices
            .iter_mut()
            .find(|device| device.name == "USB Audio Interface")
            .unwrap();
        interface.can_be_default = true;
        picker.update_devices(devices.clone());
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );

        picker.toggle_device_visibility("device-Input-USB Audio Interface");
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );
        assert!(!picker.update_devices(devices));
    }

    #[test]
    fn reordering_with_automatic_switching_off_replaces_only_a_lid_blocked_default() {
        let mut picker = Picker::preview();
        picker.priorities.skip_closed_lid_mic = true;
        picker.lid_closed = true;
        let mut tx = Step::default();
        picker.move_device_priority("device-Output-MacBook Pro Speakers", -1, &mut tx);
        assert_eq!(
            picker.controlled_device(Direction::Output).unwrap().name,
            "AirPods Pro"
        );
        picker.move_device_priority("device-Input-USB Audio Interface", -1, &mut tx);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );
    }

    #[test]
    fn closing_the_lid_keeps_the_builtin_mic_when_skipping_is_off() {
        let mut picker = Picker::preview();
        picker.update_lid(true);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );
        picker.toggle_skip_closed_lid_mic();
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );
    }

    #[test]
    fn legacy_dim_setting_enables_closed_lid_mic_skipping() {
        let priorities: Priorities =
            serde_json::from_str(r#"{"dim_closed_lid_mic":true}"#).unwrap();
        assert!(priorities.skip_closed_lid_mic);
    }

    #[test]
    fn selection_follows_bluetooth_identity_through_staggered_route_changes() {
        let mut picker = Picker::preview();
        picker.preview_bluetooth();
        let output_key = "device-Output-Bluetooth:08-00-27-10-20-30";
        picker.select_device(output_key);
        picker.paired.push(audio::BluetoothDevice {
            connected: false,
            address: "08-00-27-10-20-30".to_owned(),
            name: "Sony Headphones".to_owned(),
            has_input: true,
            has_output: true,
        });
        let mut snapshot: Vec<_> = picker
            .devices
            .iter()
            .filter(|device| device.available)
            .cloned()
            .collect();
        for (id, direction) in [(90, Direction::Input), (91, Direction::Output)] {
            snapshot.push(Device {
                id,
                uid: format!(
                    "08:00:27:10:20:30:{}",
                    direction.label().to_ascii_lowercase()
                ),
                name: "Sony Headphones".to_owned(),
                direction,
                active: false,
                available: true,
                can_be_default: true,
                bluetooth: true,
                built_in: false,
                supports_stereo_hfp: false,
            });
            picker.update_devices(snapshot.clone());
            assert_eq!(picker.selected_key().as_deref(), Some(output_key));
        }
        snapshot.retain(|device| device.id != 90);
        picker.update_devices(snapshot);
        assert_eq!(picker.selected_key().as_deref(), Some(output_key));
        assert_eq!(picker.visible_devices()[picker.selected].id, 91);
    }
}
