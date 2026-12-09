use crate::activity::{MIC_ALERT, OUTPUT_ALERT, STEREO_HFP};
use crate::bluetooth::{Action, Connections, Status};
use crate::displays::{self, DisplayPanel};
use crate::effects::{
    AudioEffect, Effect, LoginItemStatus, MediaKeys, Platform, SystemEffect, VolumeGesture, Window,
};
use crate::fake::FakePlatform;
use crate::frame::{Frame, Key, KeyInput, Mods, Motion, Step, UiEffect};
use crate::media_keys::policy::Phase;
use crate::media_keys::{self, KeyAccess, Outcome};
use crate::messages::{DisplayMsg, Msg, Report, Setting};
use crate::priorities::{MenuBarIcon, PanelOpacity, Priorities, PriorityFile, priority_uid};
#[cfg(test)]
use crate::tray::TrayGlyph;
use crate::tray::{tray_glyph, tray_label};
use crate::update::{UpdateEffect, UpdateNotice, Updates};
use patchbay_types::{self as types, Control, Device, Direction};

pub const WIDTH: f32 = 360.0;
pub const DEVICE_LIST: &str = "audio-devices";
pub const AUDIO_HEADER: &str = "audio-header";
const FIXTURE_SONY: &str = "08-00-27-10-20-30";
const FIXTURE_DDC_OUTPUT: &str = "Studio Display";

pub enum RowState<'a> {
    Idle,
    InUse,
    Disconnected,
    Connecting,
    Disconnecting,
    Failed(Action, &'a str),
    LidClosed,
}

fn control_index(direction: Direction) -> usize {
    usize::from(direction == Direction::Output)
}

struct Hold {
    device: String,
    available: Vec<String>,
}

pub struct Model {
    pub version: String,
    devices: Vec<Device>,
    pub selected: usize,
    pub drop_target: Option<(String, bool)>,
    pub priorities: Priorities,
    preview_opacity: Option<PanelOpacity>,
    pub problem: Option<String>,
    pub login_item_error: Option<String>,
    pub key_access: KeyAccess,
    key_trust_deadline: Option<f64>,
    pub airpods_status: Option<(u32, String)>,
    controls: [types::Controls; 2],
    shown: bool,
    held: [Option<Hold>; 2],
    pub max_height: Option<f32>,
    lid_closed: bool,
    pub displays: DisplayPanel,
    paired: Vec<types::BluetoothDevice>,
    bluetooth: Connections,
    pub settings_open: bool,
    pub visibility_open: bool,
    pub shortcuts_open: bool,
    pub show_shortcuts: bool,
    shortcut_deadline: Option<f64>,
    pending_selection: Option<(String, f64)>,
    pub preview_accent: Option<usize>,
    restart_pending: bool,
}

impl Model {
    fn empty() -> Self {
        Self {
            version: String::new(),
            devices: Vec::new(),
            selected: 0,
            drop_target: None,
            priorities: Priorities::default(),
            preview_opacity: None,
            problem: None,
            login_item_error: None,
            key_access: KeyAccess::Off,
            key_trust_deadline: None,
            airpods_status: None,
            controls: [types::Controls::default(); 2],
            shown: false,
            held: [None, None],
            max_height: None,
            lid_closed: false,
            displays: DisplayPanel::default(),
            paired: Vec::new(),
            bluetooth: Connections::default(),
            settings_open: false,
            visibility_open: false,
            shortcuts_open: false,
            show_shortcuts: false,
            shortcut_deadline: None,
            pending_selection: None,
            preview_accent: None,
            restart_pending: false,
        }
    }

    pub fn live(priorities: Priorities, platform: &mut dyn Platform) -> Self {
        let mut model = Self {
            priorities,
            displays: DisplayPanel::live(),
            ..Self::empty()
        };
        model.refresh(platform);
        model.publish_alerts(platform);
        if let Err(error) = platform.perform(SystemEffect::SetPanelOpacity(model.panel_opacity())) {
            model.problem = Some(error);
        }
        model
    }

    fn preview() -> Self {
        Self {
            shown: true,
            held: [None, None],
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
        }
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

    pub fn selected_key(&self) -> Option<String> {
        self.visible_devices()
            .get(self.selected)
            .map(|device| device_key(device))
    }

    fn focus_audio(&self, tx: &mut Step<'_>, visible: bool) {
        if self.priorities.audio_open {
            tx.ui.push(UiEffect::Focus(DEVICE_LIST.into(), visible));
        } else {
            tx.ui.push(UiEffect::Focus(AUDIO_HEADER.into(), visible));
        }
    }

    fn lid_blocks(&self, device: &Device) -> bool {
        self.priorities.skip_closed_lid_mic
            && self.lid_closed
            && device.built_in
            && device.direction == Direction::Input
    }

    fn can_select(&self, device: &Device) -> bool {
        device.available && device.can_be_default && !self.lid_blocks(device)
    }

    fn tray_effect(&self) -> SystemEffect<'static> {
        let output = self.controlled_device(Direction::Output);
        SystemEffect::SetTray(
            tray_glyph(self.priorities.menu_bar_icon, output),
            tray_label(output),
        )
    }

    fn alert_effect(&self) -> SystemEffect<'static> {
        let bits = [
            (self.priorities.notify_input, MIC_ALERT),
            (self.priorities.notify_output, OUTPUT_ALERT),
            (self.priorities.stereo_hfp, STEREO_HFP),
        ]
        .into_iter()
        .filter_map(|(enabled, bit)| enabled.then_some(bit))
        .fold(0, |bits, bit| bits | bit);
        SystemEffect::SetAlerts(bits)
    }

    pub fn controlled_device(&self, direction: Direction) -> Option<&Device> {
        self.devices
            .iter()
            .find(|device| device.available && device.direction == direction && device.active)
    }

    pub fn panel_opacity(&self) -> PanelOpacity {
        self.preview_opacity
            .unwrap_or(self.priorities.panel_opacity_offset)
    }

    pub fn controls(&self, direction: Direction) -> types::Controls {
        self.controls[control_index(direction)]
    }
}

pub struct Root {
    model: Model,
    platform: Box<dyn Platform>,
    double_click_interval: fn() -> f64,
}

impl std::ops::Deref for Root {
    type Target = Model;
    fn deref(&self) -> &Model {
        self.model()
    }
}

impl Root {
    pub fn new(model: Model, platform: Box<dyn Platform>) -> Self {
        Self {
            model,
            platform,
            double_click_interval: || 0.5,
        }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    #[cfg(test)]
    fn with_priorities(path: Result<std::path::PathBuf, String>) -> Self {
        let (file, priorities) = PriorityFile::load(path);
        Self::new(
            Model {
                priorities,
                ..Model::empty()
            },
            Box::new(FakePlatform::new(file, None)),
        )
    }

    pub fn preview() -> Self {
        Self::preview_with(None, None)
    }

    pub fn preview_with(accent: Option<usize>, window: Option<crate::fake::FixtureWindow>) -> Self {
        let native_window = window.is_some();
        let mut picker = Self::new(
            Model::preview(),
            Box::new(FakePlatform::new(PriorityFile::InMemory, window)),
        );
        picker.model.preview_accent = accent;
        picker.model.priorities.sort(&mut picker.model.devices);
        picker.model.select_active_output();
        picker.model.update_controls(picker.platform.as_mut());
        if native_window {
            picker.model.priorities.skip_closed_lid_mic = true;
            picker
                .model
                .add_fixture_bluetooth(FIXTURE_SONY, "Sony Headphones");
            picker.model.priorities.sort(&mut picker.model.devices);
            picker.model.select_active_output();
        }
        picker
    }

    pub fn configured(mut self, version: String, double_click_interval: fn() -> f64) -> Self {
        self.model.version = version;
        self.double_click_interval = double_click_interval;
        self
    }

    pub fn double_click_interval(&self) -> f64 {
        (self.double_click_interval)()
    }

    pub fn preview_settings(&mut self) {
        self.preview_bluetooth();
        self.model.priorities.audio_open = false;
        self.model.settings_open = true;
        self.model.visibility_open = true;
        self.model.shortcuts_open = true;
    }

    pub fn preview_displays(&mut self) {
        self.model.priorities.audio_open = false;
        self.model.priorities.displays_open = true;
    }

    pub fn preview_overview(&mut self) {
        self.model.priorities.audio_open = true;
        self.model.priorities.displays_open = true;
    }

    pub fn preview_shortcuts(&mut self) {
        self.preview_graphite();
        self.model.show_shortcuts = true;
    }

    pub fn preview_bluetooth(&mut self) {
        self.model.add_fixture_bluetooth(FIXTURE_SONY, "Sony Headphones");
        self.model.priorities.sort(&mut self.model.devices);
        self.model.select_active_output();
    }

    pub fn preview_graphite(&mut self) {
        self.model.preview_accent.get_or_insert(5);
        self.model.select_device("device-Output-MacBook Pro Speakers");
        self.model.priorities.displays_open = true;
    }

    pub fn preview_unknown_ddc_volume(&mut self) {
        self.model.fixture_external_default(self.platform.as_mut());
        self.model.audio(
            self.platform.as_mut(),
            AudioEffect::FixtureControls(
                Direction::Output,
                types::Controls {
                    volume: Control::Unknown,
                    muted: Control::Known(true),
                },
            ),
        );
    }

    pub fn preview_states(&mut self) {
        const FAILED: &str = "08-00-27-10-20-31";
        self.model.add_fixture_bluetooth(FIXTURE_SONY, "Sony Headphones");
        self.model.add_fixture_bluetooth(FAILED, "AirPods Max");
        self.model.priorities.sort(&mut self.model.devices);
        self.model.priorities.skip_closed_lid_mic = true;
        self.model.update_lid(self.platform.as_mut(), true);
        if let Some(output) = self.controlled_device(Direction::Output).cloned() {
            self.model.priorities.toggle_hidden(&output);
        }
        self.model
            .bluetooth
            .start(FIXTURE_SONY.to_owned(), Action::Connect(Direction::Output));
        if let Some(request) = self
            .model
            .bluetooth
            .start(FAILED.to_owned(), Action::Connect(Direction::Output))
        {
            self.model.bluetooth.fail(FAILED, request, request.timeout());
        }
        self.preview_graphite();
        self.model.update_controls(self.platform.as_mut());
    }

    pub fn preview_full(&mut self) {
        self.preview_states();
        self.model
            .add_fixture_bluetooth("08-00-27-10-20-32", "Powerbeats Pro");
        for (name, direction) in [
            ("C922 Pro Stream Webcam", Direction::Input),
            ("iPhone Microphone", Direction::Input),
            ("BlackHole 16ch", Direction::Output),
        ] {
            self.model.devices.push(Device {
                id: self.model.devices.len() as u32,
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
        self.model.priorities.sort(&mut self.model.devices);
        self.model.displays.levels.truncate(1);
        self.model.displays.screens.truncate(1);
        self.preview_graphite();
        self.model.update_controls(self.platform.as_mut());
        let mut controls = self.controls(Direction::Output);
        controls.muted = Control::Known(true);
        self.model.audio(
            self.platform.as_mut(),
            AudioEffect::FixtureControls(Direction::Output, controls),
        );
    }

    pub fn dispatch(&mut self, msg: Msg, frame: Frame<'_>) -> (bool, Vec<UiEffect>) {
        let (handled, step) = self.model.update(self.platform.as_mut(), msg, frame);
        for effect in step.effects {
            match effect {
                Effect::System(effect) => {
                    if let Err(error) = self.platform.perform(effect) {
                        self.model.problem = Some(error);
                    }
                }
                Effect::Audio(effect) => {
                    self.model.audio(self.platform.as_mut(), effect);
                }
                Effect::Display(effect) => self.model.perform_display(self.platform.as_mut(), effect),
            }
        }
        (handled, step.ui)
    }

    pub fn login_item_status(&self) -> LoginItemStatus {
        self.platform.login_item_status()
    }

    pub fn updates(&self) -> Option<Updates> {
        self.platform.updates()
    }

    pub fn priority_error(&self) -> Option<&str> {
        self.platform.preferences().load_error()
    }
}

impl Model {
    fn add_fixture_bluetooth(&mut self, address: &str, name: &str) {
        let first_id = 900 + self.devices.len() as u32;
        for (id, direction) in [(first_id, Direction::Input), (first_id + 1, Direction::Output)] {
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

    fn toggle_shortcuts(&mut self) {
        self.shortcuts_open = !self.shortcuts_open;
    }

    fn cancel_drop(&mut self) {
        self.drop_target = None;
    }

    fn refresh(&mut self, platform: &mut dyn Platform) -> bool {
        let previous_lid = self.lid_closed;
        self.lid_closed = platform.lid_is_closed().unwrap_or(previous_lid);
        let Some(devices) = platform.devices() else {
            return false;
        };
        match devices {
            Ok(devices) => self.update_devices(platform, devices) || previous_lid != self.lid_closed,
            Err(error) => {
                let changed = self.problem.as_ref() != Some(&error) || previous_lid != self.lid_closed;
                self.problem = Some(error);
                changed
            }
        }
    }

    fn update_devices(&mut self, platform: &mut dyn Platform, mut devices: Vec<Device>) -> bool {
        let selected = self.selected_key();
        let previous_problem = self.problem.clone();
        let controls = self.controls;
        let status_changed = self.bluetooth.observe(&devices);
        let mut priorities = self.priorities.clone();
        if priorities.remember_bluetooth(&devices) {
            if platform.preferences().allows_automatic_save() {
                self.save(platform, priorities);
            } else {
                self.priorities = priorities;
            }
        }
        if let Some(paired) = platform.paired_devices() {
            self.paired = paired;
        }
        devices.extend(self.priorities.disconnected_bluetooth(&devices, &self.paired));
        self.priorities.sort(&mut devices);

        let previous = std::mem::replace(&mut self.devices, devices);
        self.release_stale_holds();
        self.apply_priorities(platform);
        self.reselect(platform, selected.as_deref());
        self.sync_tray(platform);
        self.devices != previous
            || status_changed
            || self.problem != previous_problem
            || self.controls != controls
    }

    fn update<'a>(&mut self, platform: &mut dyn Platform, msg: Msg, frame: Frame<'a>) -> (bool, Step<'a>) {
        let mut step = Step {
            frame,
            ..Step::default()
        };
        let opacity = self.panel_opacity();
        let handled = self.handle(platform, msg, &mut step);
        if !self.settings_open {
            self.preview_opacity = None;
        }
        if self.panel_opacity() != opacity {
            step.effects.push(Effect::System(SystemEffect::SetPanelOpacity(
                self.panel_opacity(),
            )));
        }
        step.effects
            .extend(self.displays.take_effects().into_iter().map(Effect::Display));
        (handled, step)
    }

    fn handle(&mut self, platform: &mut dyn Platform, msg: Msg, tx: &mut Step<'_>) -> bool {
        match msg {
            Msg::Dismiss => self.dismiss(platform),
            Msg::PreviewPanelOpacity(opacity) => self.preview_opacity = opacity,
            Msg::Setting(setting) => match setting {
                Setting::OpenAtLogin(on) => self.set_open_at_login(platform, on),
                Setting::AutoUpdate => self.toggle_auto_update(platform),
                Setting::Automatic => self.toggle_automatic(platform),
                Setting::CompactRows => self.toggle_compact_rows(platform),
                Setting::InputAlert => self.toggle_input_alert(platform),
                Setting::OutputAlert => self.toggle_output_alert(platform),
                Setting::BluetoothDisconnection => self.toggle_bluetooth_disconnection(platform),
                Setting::SkipClosedLidMic => self.toggle_skip_closed_lid_mic(platform),
                Setting::HardwareKeys => self.toggle_hardware_keys(platform),
                Setting::StereoHfp => self.toggle_stereo_hfp(platform),
                Setting::Shortcuts => self.toggle_shortcuts(),
                Setting::MenuBarIcon(mode) => self.set_menu_bar_icon(platform, mode),
                Setting::PanelOpacity(opacity) => {
                    self.preview_opacity = None;
                    if self.priorities.panel_opacity_offset != opacity {
                        let mut priorities = self.priorities.clone();
                        priorities.panel_opacity_offset = opacity;
                        self.save(platform, priorities);
                    }
                }
            },
            Msg::SelectDevice(key) => self.select_device(&key),
            Msg::ToggleVisibilityFor(key) => self.toggle_device_visibility(platform, &key),
            Msg::ToggleVisibilityGroup(name) => self.toggle_group_visibility(platform, &name),
            Msg::CancelPendingSelection => self.cancel_pending_selection(),
            Msg::CancelClick(key) => self.cancel_click_selection(&key),
            Msg::CancelDrop => self.cancel_drop(),
            Msg::Mute(direction) => tx.effects.push(Effect::Audio(AudioEffect::ToggleMute(direction))),
            Msg::Volume(direction, value, gesture) => {
                tx.effects
                    .push(Effect::Audio(AudioEffect::SetVolume(direction, value, gesture)));
            }
            Msg::AdjustVolume(direction, delta) => self.adjust_volume(platform, direction, delta),
            Msg::Display(command) => match command {
                DisplayMsg::Select(uuid) => self.displays.select(&uuid),
                DisplayMsg::Set(uuid, level) => self.displays.set(&uuid, level),
                DisplayMsg::Preview(uuid, level) => self.displays.preview(&uuid, level),
                DisplayMsg::Finish {
                    uuid,
                    level,
                    original,
                    cancelled,
                } => self.displays.finish_drag(&uuid, level, original, cancelled),
                DisplayMsg::Choose(uuid, resolution) => {
                    self.displays.choose_resolution(&uuid, resolution);
                }
            },
            Msg::TrayReady => tx.effects.push(Effect::System(self.tray_effect())),
            Msg::MediaKeysReady => self.media_keys_ready(platform),
            Msg::Report(report) => return self.report(platform, report, tx),
            Msg::Open(click) => self.open_at(platform, tx, click),
            Msg::Key(event) => return self.key(platform, &event, tx),
            Msg::ListKey(event) => return self.device_list_key(platform, &event, tx),
            Msg::KeyUp(event) => return self.fixture_key_up(platform, &event, tx),
            Msg::Modifiers(mods) => self.modifiers(mods, tx),
            Msg::Tick(now) => return self.poll(platform, now, tx),
            Msg::ToggleSettings => self.toggle_settings(tx),
            Msg::ToggleVisibility => self.toggle_visibility_options(tx),
            Msg::ToggleDisplays => self.toggle_displays(platform, tx),
            Msg::ToggleAudio => self.toggle_audio(platform, tx),
            Msg::OpenLoginItemsSettings => {
                tx.effects
                    .push(Effect::System(SystemEffect::OpenLoginItemsSettings));
            }
            Msg::Update(effect) => tx.effects.push(Effect::System(SystemEffect::Update(effect))),
            Msg::AllowHardwareKeys => self.allow_hardware_keys(platform, tx),
            Msg::SelectAfterClick(key) => self.select_after_click(platform, &key, tx),
            Msg::DoubleClick(key) => self.double_click(platform, &key, tx),
            Msg::Connect(key, connect) => self.set_bluetooth_connection(platform, &key, connect, tx),
            Msg::MovePriority(key, delta) => self.move_device_priority(platform, &key, delta, tx),
            Msg::DragPriority {
                source,
                target,
                finished,
            } => self.drag_priority(platform, &source, target.as_deref(), finished, tx),
        }
        true
    }

    fn report(&mut self, platform: &mut dyn Platform, report: Report, tx: &mut Step<'_>) -> bool {
        match report {
            Report::DevicesChanged => self.audio_changed(platform, tx),
            Report::ControlsChanged => {
                self.update_controls(platform);
                true
            }
            Report::AirPods(status) => {
                self.airpods_status = status;
                true
            }
            Report::KeyAccess(access) => self.media_keys_status(access, tx),
            Report::MediaKey(outcome) => self.media_key_applied(platform, outcome),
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
                if self.displays.resolution_applied(session, &uuid, &name, result) {
                    self.screens_reconfigured(platform);
                }
                true
            }
            Report::BluetoothDone {
                address,
                request,
                error,
            } => {
                let changed = self.audio_changed(platform, tx);
                error.is_some_and(|error| self.bluetooth.fail(&address, request, error)) || changed
            }
            Report::Audio(report) => self.audio(platform, AudioEffect::Report(report)),
            Report::Update(UpdateNotice::Changed) => true,
            Report::Update(UpdateNotice::Ready) => {
                if self.shown {
                    self.restart_pending = true;
                } else {
                    self.install_update(platform);
                }
                true
            }
        }
    }

    fn audio_changed(&mut self, platform: &mut dyn Platform, tx: &mut Step<'_>) -> bool {
        let previous: Vec<_> = self.visible_devices().into_iter().map(device_key).collect();
        let changed = self.refresh(platform);
        if self.shown && !self.visible_devices().into_iter().map(device_key).eq(previous) {
            tx.ui.push(UiEffect::Animate(Motion::DeviceList));
        }
        changed
    }

    fn reselect(&mut self, platform: &mut dyn Platform, selected: Option<&str>) {
        let devices = self.visible_devices();
        self.selected = selected
            .and_then(|key| devices.iter().position(|device| device_key(device) == key))
            .unwrap_or_else(|| self.selected.min(devices.len().saturating_sub(1)));
        self.update_controls(platform);
    }

    #[cfg(test)]
    fn open(&mut self, platform: &mut dyn Platform, tx: &mut Step<'_>) {
        self.open_at(platform, tx, None);
    }

    fn open_at(
        &mut self,
        platform: &mut dyn Platform,
        tx: &mut Step<'_>,
        click: Option<patchbay_types::ClickPoint>,
    ) {
        self.problem = None;
        self.login_item_error = None;
        self.shown = true;
        self.audio(platform, AudioEffect::Open);
        if self.priorities.hardware_keys && platform.has_media_keys() {
            let _ = platform.perform(SystemEffect::MediaKeys(MediaKeys::Recheck));
            if self.key_access == KeyAccess::Needed {
                let deadline = tx.frame.now + 1.0;
                self.key_trust_deadline = Some(deadline);
                tx.ui.push(UiEffect::WakeAt(deadline));
            }
        }
        self.refresh(platform);
        self.select_active_output();
        self.focus_audio(tx, false);
        self.update_controls(platform);
        if self.priorities.displays_open {
            self.displays.start();
            self.flush_displays(platform);
        }
        self.window(platform, Window::Open(click));
    }

    fn screens_reconfigured(&mut self, platform: &mut dyn Platform) {
        if self.shown {
            self.window(platform, Window::Reposition);
        }
    }

    fn select_active_output(&mut self) {
        self.selected = self
            .visible_devices()
            .iter()
            .position(|device| device.direction == Direction::Output && device.active)
            .unwrap_or_default();
    }

    fn dismiss(&mut self, platform: &mut dyn Platform) {
        self.shown = false;
        self.displays.stop();
        self.flush_displays(platform);
        self.audio(platform, AudioEffect::Close);
        self.settings_open = false;
        self.visibility_open = false;
        self.shortcuts_open = false;
        self.show_shortcuts = false;
        self.shortcut_deadline = None;
        self.pending_selection = None;
        self.bluetooth.clear_failures();
        self.drop_target = None;
        self.window(platform, Window::Hide);
        if std::mem::take(&mut self.restart_pending) {
            self.install_update(platform);
        }
    }

    fn install_update(&mut self, platform: &mut dyn Platform) {
        if let Err(error) = platform.perform(SystemEffect::Update(UpdateEffect::Install)) {
            self.problem = Some(error);
        }
    }

    fn window(&mut self, platform: &mut dyn Platform, window: Window) {
        match platform.perform(SystemEffect::Window(window)) {
            Ok(receipt) if !matches!(window, Window::Hide) => self.max_height = receipt.height,
            Err(error) => self.problem = Some(error),
            _ => {}
        }
    }

    fn toggle_audio(&mut self, platform: &mut dyn Platform, tx: &mut Step<'_>) {
        self.priorities.audio_open = !self.priorities.audio_open;
        self.save_section_preferences(platform);
        self.focus_audio(tx, true);
    }

    fn toggle_displays(&mut self, platform: &mut dyn Platform, tx: &mut Step<'_>) {
        self.priorities.displays_open = !self.priorities.displays_open;
        self.save_section_preferences(platform);
        if self.priorities.displays_open {
            self.displays.start();
            self.flush_displays(platform);
        } else {
            self.displays.stop();
            self.flush_displays(platform);
        }
        tx.ui.push(UiEffect::Focus(displays::HEADER.into(), true));
    }

    fn save_section_preferences(&mut self, platform: &mut dyn Platform) {
        if platform.preferences().allows_automatic_save()
            && let Err(error) = platform.perform(SystemEffect::SavePriorities(&self.priorities))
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

    fn reorder(&mut self, platform: &mut dyn Platform, delta: isize, tx: &mut Step<'_>) {
        if let Some(destination) = self.selected.checked_add_signed(delta) {
            self.move_priority(platform, self.selected, destination, tx);
        }
    }

    fn drag_priority(
        &mut self,
        platform: &mut dyn Platform,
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
            devices.iter().position(|device| device_key(device) == source),
            devices.iter().position(|device| device_key(device) == target),
        ) else {
            return;
        };
        if devices[from].direction != devices[to].direction {
            return;
        }
        if finished {
            self.move_priority(platform, from, to, tx);
        } else {
            self.drop_target = Some((target.to_owned(), from < to));
        }
    }

    fn move_device_priority(
        &mut self,
        platform: &mut dyn Platform,
        key: &str,
        delta: isize,
        tx: &mut Step<'_>,
    ) {
        if let Some(from) = self
            .visible_devices()
            .iter()
            .position(|device| device_key(device) == key)
            && let Some(to) = from.checked_add_signed(delta)
        {
            self.move_priority(platform, from, to, tx);
        }
    }

    fn move_priority(&mut self, platform: &mut dyn Platform, from: usize, to: usize, tx: &mut Step<'_>) {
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
        if self.save(platform, priorities) {
            self.priorities.sort(&mut self.devices);
            self.held[hold_index(direction)] = None;
            self.apply_priority(platform, direction);
            self.reselect(platform, Some(&key));
            tx.ui.push(UiEffect::Animate(Motion::Priority));
        }
    }

    fn toggle_automatic(&mut self, platform: &mut dyn Platform) {
        let selected = self.selected_key();
        let mut priorities = self.priorities.clone();
        priorities.automatic = !priorities.automatic;
        let enabled = priorities.automatic;
        if self.save(platform, priorities) {
            self.held = [None, None];
            if enabled {
                self.apply_priorities(platform);
                self.reselect(platform, selected.as_deref());
            }
        }
    }

    fn available_keys(&self, direction: Direction) -> Vec<String> {
        let mut keys: Vec<String> = self
            .devices
            .iter()
            .filter(|device| device.direction == direction && device.available)
            .map(device_key)
            .collect();
        keys.sort();
        keys
    }

    fn release_stale_holds(&mut self) {
        for direction in [Direction::Output, Direction::Input] {
            if self.held[hold_index(direction)]
                .as_ref()
                .is_some_and(|hold| hold.available != self.available_keys(direction))
            {
                self.held[hold_index(direction)] = None;
            }
        }
    }

    fn apply_priorities(&mut self, platform: &mut dyn Platform) {
        self.apply_priority(platform, Direction::Output);
        self.apply_priority(platform, Direction::Input);
    }

    fn priority_selection(&self, direction: Direction) -> Option<SystemEffect<'_>> {
        let lid_blocked = self
            .controlled_device(direction)
            .is_some_and(|device| self.lid_blocks(device));
        if !lid_blocked && !self.priorities.automatic {
            return None;
        }
        let hold = self.held[hold_index(direction)].as_ref().filter(|_| !lid_blocked);
        let device = match hold {
            Some(hold) => self
                .devices
                .iter()
                .find(|device| device_key(device) == hold.device && self.can_select(device)),
            None => self.devices.iter().find(|device| {
                device.direction == direction && self.can_select(device) && !self.priorities.is_hidden(device)
            }),
        }?;
        (!device.active).then_some(SystemEffect::SelectDefault(device))
    }

    fn apply_priority(&mut self, platform: &mut dyn Platform, direction: Direction) {
        let Some(selection) = self.priority_selection(direction) else {
            return;
        };
        let result = platform.perform(selection);
        if let Some(id) = platform.default_device_id(direction) {
            self.mark_active(platform, id, direction);
        }
        if let Err(error) = result {
            self.problem = Some(error);
        }
    }

    fn mark_active(&mut self, platform: &mut dyn Platform, id: u32, direction: Direction) {
        for device in self
            .devices
            .iter_mut()
            .filter(|device| device.direction == direction)
        {
            device.active = device.available && device.id == id;
        }
        if direction == Direction::Output {
            self.sync_tray(platform);
        }
    }

    fn set_open_at_login(&mut self, platform: &mut dyn Platform, on: bool) {
        let effect = match (platform.login_item_status(), on) {
            (LoginItemStatus::NotRegistered, true) | (LoginItemStatus::Enabled, false) => {
                Some(SystemEffect::SetOpenAtLogin(on))
            }
            (LoginItemStatus::RequiresApproval, true) => Some(SystemEffect::OpenLoginItemsSettings),
            _ => None,
        };
        self.login_item_error = effect.and_then(|effect| platform.perform(effect).err());
    }

    fn toggle_settings(&mut self, tx: &mut Step<'_>) {
        self.settings_open = !self.settings_open;
        tx.ui.push(UiEffect::Animate(Motion::Standard));
        tx.ui.push(UiEffect::Focus("settings".into(), tx.frame.by_keys));
    }

    fn toggle_auto_update(&mut self, platform: &mut dyn Platform) {
        let mut priorities = self.priorities.clone();
        priorities.auto_update = !priorities.auto_update;
        let enabled = priorities.auto_update;
        if self.save(platform, priorities) {
            self.set_update_enabled(platform, enabled);
        }
    }

    fn set_update_enabled(&mut self, platform: &mut dyn Platform, enabled: bool) {
        if let Err(error) = platform.perform(SystemEffect::Update(UpdateEffect::SetEnabled(enabled))) {
            self.problem = Some(error);
        }
    }

    fn toggle_compact_rows(&mut self, platform: &mut dyn Platform) {
        let mut priorities = self.priorities.clone();
        priorities.compact_rows = !priorities.compact_rows;
        self.save(platform, priorities);
    }

    fn set_menu_bar_icon(&mut self, platform: &mut dyn Platform, mode: MenuBarIcon) {
        let mut priorities = self.priorities.clone();
        priorities.menu_bar_icon = mode;
        if self.save(platform, priorities) {
            self.sync_tray(platform);
        }
    }

    fn toggle_skip_closed_lid_mic(&mut self, platform: &mut dyn Platform) {
        let mut priorities = self.priorities.clone();
        priorities.skip_closed_lid_mic = !priorities.skip_closed_lid_mic;
        if self.save(platform, priorities) {
            let closed = platform.lid_is_closed().unwrap_or(self.lid_closed);
            self.update_lid(platform, closed);
        }
    }

    fn update_lid(&mut self, platform: &mut dyn Platform, closed: bool) {
        let selected = self.selected_key();
        self.lid_closed = closed;
        self.apply_priority(platform, Direction::Input);
        self.reselect(platform, selected.as_deref());
    }

    fn toggle_bluetooth_disconnection(&mut self, platform: &mut dyn Platform) {
        let mut priorities = self.priorities.clone();
        priorities.bluetooth_disconnection = !priorities.bluetooth_disconnection;
        self.save(platform, priorities);
    }

    fn media_keys_ready(&mut self, platform: &mut dyn Platform) {
        let effect = SystemEffect::MediaKeys(MediaKeys::SetWanted {
            on: self.priorities.hardware_keys,
            prompt: false,
        });
        if let Ok(receipt) = platform.perform(effect)
            && let Some(access @ KeyAccess::Failed(_)) = receipt.access
        {
            self.key_access = access;
        }
    }

    fn toggle_hardware_keys(&mut self, platform: &mut dyn Platform) {
        let mut priorities = self.priorities.clone();
        let on = !priorities.hardware_keys;
        priorities.hardware_keys = on;
        if let Err(error) = self.save_priorities(platform, priorities) {
            self.problem = Some(error);
            return;
        }
        if let Ok(receipt) =
            platform.perform(SystemEffect::MediaKeys(MediaKeys::SetWanted { on, prompt: on }))
            && let Some(access) = receipt.access
        {
            self.key_access = access;
        }
    }

    fn allow_hardware_keys(&mut self, platform: &mut dyn Platform, tx: &mut Step<'_>) {
        if self.priorities.hardware_keys
            && self.key_access == KeyAccess::Needed
            && let Ok(receipt) = platform.perform(SystemEffect::MediaKeys(MediaKeys::Allow(tx.frame.now)))
        {
            if let Some(access) = receipt.access {
                self.key_access = access;
            }
            if let Some(wake) = receipt.wake {
                tx.ui.push(UiEffect::WakeAt(wake));
            }
        }
    }

    fn media_keys_status(&mut self, access: KeyAccess, tx: &mut Step<'_>) -> bool {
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

    fn media_key_applied(&mut self, platform: &mut dyn Platform, outcome: Outcome) -> bool {
        match outcome {
            Outcome::Volume {
                device,
                uid,
                volume,
                muted,
            } => self.audio(
                platform,
                AudioEffect::HardwareVolume {
                    device,
                    uid,
                    volume,
                    muted,
                },
            ),
            Outcome::Brightness { uuid, level } => self.displays.key_applied(&uuid, level),
            Outcome::Failed { brightness, message } => {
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

    fn toggle_visibility_options(&mut self, tx: &mut Step<'_>) {
        self.visibility_open = !self.visibility_open;
        tx.ui.push(UiEffect::Animate(Motion::Standard));
    }

    fn toggle_device_visibility(&mut self, platform: &mut dyn Platform, key: &str) {
        let Some(device) = self.devices.iter().find(|device| device_key(device) == key) else {
            return;
        };
        let selected = self.selected_key();
        let direction = device.direction;
        let mut priorities = self.priorities.clone();
        priorities.toggle_hidden(device);
        if self.save(platform, priorities) {
            self.held[hold_index(direction)] = None;
            self.apply_priority(platform, direction);
            self.reselect(platform, selected.as_deref());
        }
    }

    fn toggle_group_visibility(&mut self, platform: &mut dyn Platform, name: &str) {
        let group: Vec<Device> = self
            .devices
            .iter()
            .filter(|device| device.name == name)
            .cloned()
            .collect();
        if group.is_empty() {
            return;
        }
        let hide = group.iter().all(|device| !self.priorities.is_hidden(device));
        let selected = self.selected_key();
        let mut priorities = self.priorities.clone();
        for device in &group {
            priorities.set_hidden(device, hide);
        }
        if self.save(platform, priorities) {
            for direction in [Direction::Input, Direction::Output] {
                if group.iter().any(|device| device.direction == direction) {
                    self.held[hold_index(direction)] = None;
                    self.apply_priority(platform, direction);
                }
            }
            self.reselect(platform, selected.as_deref());
        }
    }

    fn sync_tray(&mut self, platform: &mut dyn Platform) {
        if let Err(error) = platform.perform(self.tray_effect()) {
            self.problem = Some(error);
        }
    }

    fn toggle_input_alert(&mut self, platform: &mut dyn Platform) {
        let mut priorities = self.priorities.clone();
        priorities.notify_input = !priorities.notify_input;
        self.save(platform, priorities);
    }

    fn toggle_output_alert(&mut self, platform: &mut dyn Platform) {
        let mut priorities = self.priorities.clone();
        priorities.notify_output = !priorities.notify_output;
        self.save(platform, priorities);
    }

    fn toggle_stereo_hfp(&mut self, platform: &mut dyn Platform) {
        let mut priorities = self.priorities.clone();
        priorities.stereo_hfp = !priorities.stereo_hfp;
        if self.save(platform, priorities) {
            self.airpods_status = None;
        }
    }

    fn publish_alerts(&mut self, platform: &mut dyn Platform) {
        if let Err(error) = platform.perform(self.alert_effect()) {
            self.problem = Some(error);
        }
    }

    fn save(&mut self, platform: &mut dyn Platform, priorities: Priorities) -> bool {
        if let Err(error) = self.save_priorities(platform, priorities) {
            self.problem = Some(error);
            return false;
        }
        self.problem = None;
        true
    }

    fn save_priorities(&mut self, platform: &mut dyn Platform, priorities: Priorities) -> Result<(), String> {
        platform.perform(SystemEffect::SavePriorities(&priorities))?;
        self.priorities = priorities;
        self.publish_alerts(platform);
        Ok(())
    }

    fn select_device(&mut self, key: &str) {
        self.pending_selection = None;
        if let Some(index) = self
            .visible_devices()
            .iter()
            .position(|device| device_key(device) == key)
        {
            self.selected = index;
        }
    }

    fn select_after_click(&mut self, platform: &mut dyn Platform, key: &str, tx: &mut Step<'_>) {
        if !tx.frame.pointer {
            self.select_device(key);
            tx.ui.push(UiEffect::Focus(key.into(), tx.frame.by_keys));
        } else if self.switchable(key) {
            tx.ui.push(UiEffect::Focus(DEVICE_LIST.into(), false));
            self.select_device(key);
            self.switch_default(platform, tx, key, false);
        } else {
            tx.ui.push(UiEffect::Focus(DEVICE_LIST.into(), false));
            let deadline = tx.frame.now + tx.frame.double_click_interval;
            self.pending_selection = Some((key.to_owned(), deadline));
            tx.ui.push(UiEffect::WakeAt(deadline));
        }
    }

    fn switchable(&self, key: &str) -> bool {
        self.visible_devices()
            .iter()
            .any(|device| device_key(device) == key && !device.active && self.can_select(device))
    }

    fn cancel_click_selection(&mut self, key: &str) {
        if self
            .pending_selection
            .as_ref()
            .is_some_and(|(pending, _)| pending == key)
        {
            self.pending_selection = None;
        }
    }

    fn cancel_pending_selection(&mut self) {
        self.pending_selection = None;
    }

    fn double_click(&mut self, platform: &mut dyn Platform, key: &str, tx: &mut Step<'_>) {
        self.cancel_click_selection(key);
        self.set_bluetooth_connection(platform, key, true, tx);
    }

    fn modifiers(&mut self, mods: Mods, tx: &mut Step<'_>) {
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

    fn poll(&mut self, platform: &mut dyn Platform, now: f64, tx: &mut Step<'_>) -> bool {
        let mut changed = false;
        if self.shown
            && self.priorities.hardware_keys
            && self.key_access == KeyAccess::Needed
            && self.key_trust_deadline.is_none_or(|deadline| now >= deadline)
            && platform.has_media_keys()
        {
            let _ = platform.perform(SystemEffect::MediaKeys(MediaKeys::Recheck));
            self.key_trust_deadline = Some(now + 1.0);
            tx.ui.push(UiEffect::WakeAt(now + 1.0));
        }
        if let Some(access) = platform.poll_access(now)
            && self.priorities.hardware_keys
        {
            self.key_access = access;
            changed = true;
        }
        if self.shortcut_deadline.is_some_and(|deadline| now >= deadline) {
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
        while let Some(devices) = platform.poll_devices(now, &self.devices) {
            self.update_devices(platform, devices);
            changed = true;
        }
        changed
    }

    fn choose(&mut self, platform: &mut dyn Platform, tx: &mut Step<'_>) {
        let Some(key) = self
            .visible_devices()
            .get(self.selected)
            .map(|device| device_key(device))
        else {
            return;
        };
        self.switch_default(platform, tx, &key, true);
    }

    fn switch_default(&mut self, platform: &mut dyn Platform, tx: &mut Step<'_>, key: &str, may_close: bool) {
        let devices = self.visible_devices();
        let Some(device) = devices.iter().find(|device| device_key(device) == key) else {
            return;
        };
        if !device.available {
            self.set_bluetooth_connection(platform, key, true, tx);
            return;
        }
        if !self.can_select(device) {
            return;
        }
        let (id, direction) = (device.id, device.direction);
        let device = (*device).clone();
        match platform.perform(SystemEffect::SelectDefault(&device)) {
            Err(error) => self.problem = Some(error),
            Ok(receipt) => {
                if self.priorities.automatic {
                    self.held[hold_index(direction)] = Some(Hold {
                        device: key.to_owned(),
                        available: self.available_keys(direction),
                    });
                }
                if may_close && receipt.close_after_selection {
                    self.dismiss(platform);
                    self.refresh(platform);
                } else {
                    self.mark_active(platform, id, direction);
                    self.reselect(platform, Some(key));
                }
            }
        }
    }

    fn set_bluetooth_connection(
        &mut self,
        platform: &mut dyn Platform,
        key: &str,
        connect: bool,
        tx: &mut Step<'_>,
    ) {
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
        let Some(address) = types::address_from_audio_uid(&device.uid) else {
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
        match platform.perform(SystemEffect::Bluetooth {
            address,
            request,
            now: tx.frame.now,
        }) {
            Ok(receipt) => {
                if let Some(deadline) = receipt.wake {
                    tx.ui.push(UiEffect::WakeAt(deadline));
                }
            }
            Err(error) => self.problem = Some(error),
        }
    }

    fn fixture_external_default(&mut self, platform: &mut dyn Platform) {
        if let Some(devices) = FakePlatform::external_default(&self.devices) {
            self.update_devices(platform, devices);
        }
    }

    fn flush_displays(&mut self, platform: &mut dyn Platform) {
        for effect in self.displays.take_effects() {
            self.perform_display(platform, effect);
        }
    }

    fn perform_display(&mut self, platform: &mut dyn Platform, effect: displays::DisplayEffect) {
        if let Err(write) = platform.display_effect(effect) {
            self.displays.write_failed(write);
        }
    }

    fn audio(&mut self, platform: &mut dyn Platform, effect: AudioEffect) -> bool {
        let reply = platform.audio_effect(effect);
        self.controls = reply.controls;
        if let Some(problem) = reply.problem {
            self.problem = problem;
        }
        reply.changed
    }

    fn update_controls(&mut self, platform: &mut dyn Platform) {
        let devices = [Direction::Input, Direction::Output].map(|d| self.controlled_device(d).cloned());
        self.audio(
            platform,
            AudioEffect::Watch {
                devices,
                shown: self.shown,
            },
        );
    }

    fn adjust_volume(&mut self, platform: &mut dyn Platform, direction: Direction, delta: f32) {
        let level = self
            .controls(direction)
            .volume
            .value()
            .unwrap_or(media_keys::INITIAL_VOLUME);
        self.set_volume(platform, direction, level + delta);
    }

    fn set_volume(&mut self, platform: &mut dyn Platform, direction: Direction, value: f32) {
        self.audio(
            platform,
            AudioEffect::SetVolume(direction, value, VolumeGesture::Set),
        );
    }

    fn toggle_mute(&mut self, platform: &mut dyn Platform, direction: Direction) {
        self.audio(platform, AudioEffect::ToggleMute(direction));
    }

    fn device_list_key(&mut self, platform: &mut dyn Platform, event: &KeyInput, tx: &mut Step<'_>) -> bool {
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
                    self.reorder(platform, delta, tx);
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
                    self.choose(platform, tx);
                }
            }
            _ => return false,
        }
        true
    }

    fn key(&mut self, platform: &mut dyn Platform, event: &KeyInput, tx: &mut Step<'_>) -> bool {
        let phase = if tx.frame.repeat {
            Phase::Repeat
        } else {
            Phase::Down
        };
        if let Some(handled) = self.scripted_key(platform, event, phase, tx) {
            return handled;
        }
        match event.key {
            Key::Command('m') if !tx.frame.repeat => self.toggle_mute(platform, Direction::Output),
            Key::Command('-') => self.adjust_volume(platform, Direction::Output, -0.05),
            Key::Command('=') => self.adjust_volume(platform, Direction::Output, 0.05),
            Key::Command('[') if self.priorities.displays_open => self.displays.adjust_selected(-0.05),
            Key::Command(']') if self.priorities.displays_open => self.displays.adjust_selected(0.05),
            Key::Command('i') if !tx.frame.repeat => self.toggle_input_alert(platform),
            Key::Command('o') if !tx.frame.repeat => self.toggle_output_alert(platform),
            Key::Escape if self.settings_open => {
                self.settings_open = false;
                self.focus_audio(tx, true);
            }
            Key::Escape => self.dismiss(platform),
            Key::Command(',') if !tx.frame.repeat => self.toggle_settings(tx),
            Key::Command('t') if !tx.frame.repeat => self.toggle_automatic(platform),
            _ => return false,
        }
        true
    }

    fn fixture_key_up(&mut self, platform: &mut dyn Platform, event: &KeyInput, tx: &mut Step<'_>) -> bool {
        self.scripted_key(platform, event, Phase::Up, tx).unwrap_or(false)
    }

    fn scripted_key(
        &mut self,
        platform: &mut dyn Platform,
        event: &KeyInput,
        phase: Phase,
        tx: &mut Step<'_>,
    ) -> Option<bool> {
        use crate::effects::ScriptAction;
        match platform.scripted_key(event, phase, self)? {
            ScriptAction::Handled(handled) => return Some(handled),
            ScriptAction::Outcome(outcome) => {
                self.media_key_applied(platform, outcome);
            }
            ScriptAction::Devices(devices) => {
                self.update_devices(platform, devices);
            }
            ScriptAction::ToggleLid => self.update_lid(platform, !self.lid_closed),
            ScriptAction::ToggleCommand => {
                let held = self.show_shortcuts || self.shortcut_deadline.is_some();
                self.modifiers(
                    Mods {
                        cmd: !held,
                        ..Mods::default()
                    },
                    tx,
                );
            }
        }
        Some(true)
    }
}

fn hold_index(direction: Direction) -> usize {
    usize::from(direction == Direction::Output)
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
    use crate::displays::{DisplayEffect, Write};
    use crate::effects::{AudioReply, Probe, Receipt};
    use std::{cell::RefCell, rc::Rc};
    type Calls = Rc<RefCell<Vec<&'static str>>>;

    struct RecordingPlatform {
        inner: Box<dyn Platform>,
        calls: Calls,
        login_item_failure: Option<&'static str>,
    }
    fn recording_picker() -> (Root, Calls) {
        recording_picker_with_login_error(None)
    }

    fn recording_picker_with_login_error(login_item_failure: Option<&'static str>) -> (Root, Calls) {
        let Root { model, platform, .. } = Root::preview();
        let calls = Calls::default();
        (
            Root::new(
                model,
                Box::new(RecordingPlatform {
                    inner: platform,
                    calls: calls.clone(),
                    login_item_failure,
                }),
            ),
            calls,
        )
    }

    impl Probe for RecordingPlatform {
        fn login_item_status(&self) -> LoginItemStatus {
            self.inner.login_item_status()
        }
        fn native_controls(&self, device: &Device) -> types::Controls {
            self.inner.native_controls(device)
        }
        fn devices(&self) -> Option<Result<Vec<Device>, String>> {
            self.inner.devices()
        }
        fn paired_devices(&self) -> Option<Vec<types::BluetoothDevice>> {
            self.inner.paired_devices()
        }
        fn lid_is_closed(&self) -> Option<bool> {
            self.inner.lid_is_closed()
        }
        fn default_device_id(&self, d: Direction) -> Option<u32> {
            self.calls.borrow_mut().push("default");
            self.inner.default_device_id(d)
        }
    }

    impl Platform for RecordingPlatform {
        fn scripted_key(
            &mut self,
            event: &KeyInput,
            phase: Phase,
            model: &Model,
        ) -> Option<crate::effects::ScriptAction> {
            self.inner.scripted_key(event, phase, model)
        }
        fn perform(&mut self, effect: SystemEffect<'_>) -> Result<Receipt, String> {
            self.calls.borrow_mut().push(match &effect {
                SystemEffect::Window(Window::Open(_)) => "open",
                SystemEffect::Window(Window::Hide) => "hide",
                SystemEffect::Window(Window::Reposition) => "place",
                SystemEffect::SetOpenAtLogin(true) => "register",
                SystemEffect::SetOpenAtLogin(false) => "unregister",
                SystemEffect::OpenLoginItemsSettings => "login items settings",
                SystemEffect::SetAlerts(_) => "alerts",
                SystemEffect::SetPanelOpacity(_) => "opacity",
                SystemEffect::SetTray(..) => "tray",
                SystemEffect::SavePriorities(_) => "save",
                SystemEffect::MediaKeys(_) => "media keys",
                SystemEffect::Bluetooth { .. } => "bluetooth",
                SystemEffect::SelectDefault(_) => "select",
                SystemEffect::Update(UpdateEffect::Install) => "install update",
                SystemEffect::Update(UpdateEffect::SetEnabled(_)) => "auto update",
                SystemEffect::Update(_) => "update",
            });
            if matches!(effect, SystemEffect::SetOpenAtLogin(_))
                && let Some(error) = self.login_item_failure.take()
            {
                return Err(error.into());
            }
            let selects = matches!(effect, SystemEffect::SelectDefault(_));
            let mut receipt = self.inner.perform(effect)?;
            receipt.close_after_selection |= selects;
            Ok(receipt)
        }
        fn preferences(&self) -> &PriorityFile {
            self.inner.preferences()
        }
        fn display_effect(&mut self, effect: DisplayEffect) -> Result<(), Write> {
            self.calls.borrow_mut().push(match &effect {
                DisplayEffect::Start(_) => "start display",
                DisplayEffect::Stop => "stop display",
                DisplayEffect::Write(_) => "write display",
            });
            self.inner.display_effect(effect)
        }
        fn audio_effect(&mut self, effect: AudioEffect) -> AudioReply {
            self.calls.borrow_mut().push(match &effect {
                AudioEffect::Watch { .. } => "watch",
                AudioEffect::Open => "open controls",
                AudioEffect::Close => "close controls",
                AudioEffect::SetVolume(..) => "volume",
                AudioEffect::ToggleMute(_) => "mute",
                AudioEffect::Report(_) => "report",
                AudioEffect::FixtureControls(..) => "fixture",
                AudioEffect::HardwareVolume { .. } => "hardware volume",
            });
            self.inner.audio_effect(effect)
        }
    }

    use super::*;

    #[test]
    fn a_ready_update_waits_for_the_panel_to_close() {
        let (mut picker, calls) = recording_picker();
        picker.dispatch(Msg::Open(None), Frame::default());
        calls.borrow_mut().clear();
        picker.dispatch(Msg::Report(Report::Update(UpdateNotice::Ready)), Frame::default());
        assert!(!calls.borrow().contains(&"install update"));
        picker.dispatch(Msg::Dismiss, Frame::default());
        assert_eq!(calls.borrow().last(), Some(&"install update"));
        calls.borrow_mut().clear();
        picker.dispatch(Msg::Report(Report::Update(UpdateNotice::Ready)), Frame::default());
        assert_eq!(*calls.borrow(), ["install update"]);
    }

    #[test]
    fn turning_off_automatic_updates_saves_and_tells_the_updater() {
        let (mut picker, calls) = recording_picker();
        assert!(picker.priorities.auto_update);
        picker.dispatch(Msg::Setting(Setting::AutoUpdate), Frame::default());
        assert!(!picker.priorities.auto_update);
        assert!(calls.borrow().ends_with(&["save", "alerts", "auto update"]));
    }

    #[test]
    fn open_at_login_follows_system_status_and_only_writes_on_request() {
        let (mut picker, calls) = recording_picker();
        picker.dispatch(Msg::Open(None), Frame::default());
        picker.dispatch(Msg::ToggleSettings, Frame::default());
        assert_eq!(picker.login_item_status(), LoginItemStatus::NotRegistered);
        assert!(!calls.borrow().contains(&"register"));
        calls.borrow_mut().clear();
        for on in [true, true, false] {
            picker.dispatch(Msg::Setting(Setting::OpenAtLogin(on)), Frame::default());
            assert_eq!(picker.login_item_status() == LoginItemStatus::Enabled, on);
        }
        assert_eq!(*calls.borrow(), ["register", "unregister"]);
    }

    #[test]
    fn denied_login_item_directs_the_user_to_system_settings() {
        let (mut picker, calls) = recording_picker();
        picker.dispatch(Msg::Setting(Setting::OpenAtLogin(true)), Frame::default());
        picker.dispatch(
            Msg::Key(KeyInput {
                key: Key::Function(2),
                mods: Mods::default(),
            }),
            Frame::default(),
        );
        assert_eq!(picker.login_item_status(), LoginItemStatus::RequiresApproval);
        picker.dispatch(Msg::Setting(Setting::OpenAtLogin(true)), Frame::default());
        picker.dispatch(Msg::OpenLoginItemsSettings, Frame::default());
        assert_eq!(
            *calls.borrow(),
            ["register", "login items settings", "login items settings"]
        );
        assert_eq!(picker.login_item_status(), LoginItemStatus::RequiresApproval);
    }

    #[test]
    fn failed_login_item_write_preserves_system_status_and_surfaces_the_error() {
        let (mut picker, _) = recording_picker_with_login_error(Some("Registration failed"));
        picker.dispatch(Msg::Setting(Setting::OpenAtLogin(true)), Frame::default());
        assert_eq!(picker.login_item_status(), LoginItemStatus::NotRegistered);
        assert_eq!(picker.login_item_error.as_deref(), Some("Registration failed"));
        picker.dispatch(Msg::Setting(Setting::OpenAtLogin(true)), Frame::default());
        assert_eq!(picker.login_item_status(), LoginItemStatus::Enabled);
        assert_eq!(picker.login_item_error, None);
    }

    #[test]
    fn opening_with_displays_enabled_starts_a_new_worker_on_each_open() {
        let (mut picker, calls) = recording_picker();
        picker.model.priorities.displays_open = true;
        picker.model.displays = DisplayPanel::live();
        for _ in 0..2 {
            picker.dispatch(Msg::Open(None), Frame::default());
            picker.dispatch(Msg::Dismiss, Frame::default());
        }
        let display_calls: Vec<_> = calls
            .borrow()
            .iter()
            .copied()
            .filter(|call| call.ends_with("display"))
            .collect();
        assert_eq!(
            display_calls,
            ["start display", "stop display", "start display", "stop display"]
        );
    }

    #[test]
    fn each_pointer_click_uses_its_frames_double_click_interval() {
        let mut picker = Root::preview();
        let key = "device-Output-AirPods Pro";
        for (now, interval, deadline) in [(1.0, 0.75, 1.75), (2.0, 0.25, 2.25)] {
            let (_, ui) = picker.dispatch(
                Msg::SelectAfterClick(key.into()),
                Frame {
                    now,
                    double_click_interval: interval,
                    pointer: true,
                    ..Frame::default()
                },
            );
            assert_eq!(picker.model.pending_selection, Some((key.into(), deadline)));
            assert!(ui.contains(&UiEffect::WakeAt(deadline)));
        }
    }

    #[test]
    fn disclosure_and_priority_emit_their_ui_effects() {
        let mut picker = Root::preview();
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
        let (mut picker, calls) = recording_picker();
        picker.model.open(picker.platform.as_mut(), &mut Step::default());
        picker.model.screens_reconfigured(picker.platform.as_mut());
        picker.model.toggle_input_alert(picker.platform.as_mut());
        picker.model.sync_tray(picker.platform.as_mut());
        picker.model.dismiss(picker.platform.as_mut());
        assert_eq!(
            *calls.borrow(),
            [
                "open controls",
                "watch",
                "open",
                "place",
                "save",
                "alerts",
                "tray",
                "close controls",
                "hide"
            ]
        );
    }

    #[test]
    fn selection_precedes_readback_and_bluetooth_schedules_a_wake() {
        let (mut picker, calls) = recording_picker();
        picker.preview_bluetooth();
        picker.model.priorities.automatic = true;
        picker
            .model
            .devices
            .iter_mut()
            .filter(|d| d.direction == Direction::Output)
            .for_each(|d| d.active = d.name == "MacBook Pro Speakers");
        picker
            .model
            .apply_priority(picker.platform.as_mut(), Direction::Output);
        assert!(
            calls
                .borrow()
                .windows(2)
                .any(|pair| pair == ["select", "default"])
        );
        assert_eq!(
            picker.controlled_device(Direction::Output).unwrap().name,
            "AirPods Pro"
        );
        let (_, effects) = picker.dispatch(
            Msg::Connect("device-Output-Bluetooth:08-00-27-10-20-30".into(), true),
            Frame::default(),
        );
        assert_eq!(calls.borrow().last(), Some(&"bluetooth"));
        assert_eq!(effects, [UiEffect::WakeAt(0.45)]);
    }

    #[test]
    fn opacity_drag_previews_both_windows_and_saves_only_on_commit() {
        let (mut picker, calls) = recording_picker();
        picker.preview_settings();
        let opacity = PanelOpacity::from_percent(45, false);
        picker.dispatch(Msg::PreviewPanelOpacity(Some(opacity)), Frame::default());
        assert_eq!(picker.panel_opacity(), opacity);
        assert_eq!(picker.priorities.panel_opacity_offset, PanelOpacity::default());
        assert_eq!(*calls.borrow(), ["opacity"]);

        picker.dispatch(Msg::PreviewPanelOpacity(None), Frame::default());
        assert_eq!(picker.panel_opacity(), PanelOpacity::default());
        assert_eq!(*calls.borrow(), ["opacity", "opacity"]);

        picker.dispatch(Msg::PreviewPanelOpacity(Some(opacity)), Frame::default());
        picker.dispatch(Msg::Setting(Setting::PanelOpacity(opacity)), Frame::default());
        assert_eq!(picker.panel_opacity(), opacity);
        assert_eq!(
            *calls.borrow(),
            ["opacity", "opacity", "opacity", "save", "alerts"]
        );
    }

    #[test]
    fn panel_opacity_round_trips_across_appearances() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        let mut picker = Root::with_priorities(Ok(path.clone()));
        let opacity = PanelOpacity::from_percent(45, true);
        picker.dispatch(Msg::Setting(Setting::PanelOpacity(opacity)), Frame::default());
        let restored = Root::with_priorities(Ok(path));
        assert_eq!(restored.panel_opacity().percent(true), 45);
        assert_eq!(restored.panel_opacity().percent(false), 41);
    }

    #[test]
    fn volume_gestures_emit_writes_before_mute() {
        let (mut picker, calls) = recording_picker();
        for (level, gesture) in [
            (0.7, VolumeGesture::Set),
            (0.4, VolumeGesture::Drag),
            (0.3, VolumeGesture::Finish),
        ] {
            picker.dispatch(Msg::Volume(Direction::Output, level, gesture), Frame::default());
        }
        picker.dispatch(Msg::Mute(Direction::Output), Frame::default());
        assert_eq!(*calls.borrow(), ["volume", "volume", "volume", "mute"]);
    }

    #[test]
    fn disclosure_toggles_survive_reopening_and_reloading() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        let mut picker = Root::with_priorities(Ok(path.clone()));
        let mut tx = Step::default();
        picker.model.open(picker.platform.as_mut(), &mut tx);
        picker.model.toggle_audio(picker.platform.as_mut(), &mut tx);
        let saved = Priorities::load(&path).unwrap();
        assert!(!saved.audio_open);
        assert!(!saved.displays_open);
        picker.model.toggle_displays(picker.platform.as_mut(), &mut tx);
        picker.model.dismiss(picker.platform.as_mut());
        picker.model.open(picker.platform.as_mut(), &mut tx);
        assert!(!picker.model.priorities.audio_open);
        assert!(picker.model.priorities.displays_open);

        let mut restarted = Root::with_priorities(Ok(path));
        restarted.model.open(restarted.platform.as_mut(), &mut tx);
        assert!(!restarted.model.priorities.audio_open);
        assert!(restarted.model.priorities.displays_open);
    }

    #[test]
    fn a_failed_disclosure_save_keeps_the_new_state_in_memory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        let mut picker = Root::with_priorities(Ok(path.clone()));
        std::fs::create_dir(path).unwrap();
        picker
            .model
            .toggle_audio(picker.platform.as_mut(), &mut Step::default());
        assert!(!picker.model.priorities.audio_open);
        assert!(picker.model.problem.is_some());
    }

    #[test]
    fn a_failed_automatic_switching_save_keeps_a_clicked_default_held() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        let mut picker = Root::with_priorities(Ok(path.clone()));
        std::fs::create_dir(path).unwrap();
        let output = hold_index(Direction::Output);
        picker.model.held[output] = Some(Hold {
            device: String::new(),
            available: Vec::new(),
        });
        picker.model.toggle_automatic(picker.platform.as_mut());
        assert!(picker.model.problem.is_some());
        assert!(picker.model.held[output].is_some());
    }

    #[test]
    fn tray_follows_the_active_output_and_saved_mode() {
        use crate::device_kind::DeviceKind;
        let mut picker = Root::preview();
        let glyph = |p: &Root| tray_glyph(p.priorities.menu_bar_icon, p.controlled_device(Direction::Output));
        assert_eq!(glyph(&picker), TrayGlyph::Kind(DeviceKind::Earbuds));
        let speakers = picker
            .model
            .devices
            .iter()
            .find(|d| d.name == "MacBook Pro Speakers")
            .unwrap()
            .id;
        picker
            .model
            .mark_active(picker.platform.as_mut(), speakers, Direction::Output);
        assert_eq!(glyph(&picker), TrayGlyph::Kind(DeviceKind::BuiltIn));
        picker
            .model
            .set_menu_bar_icon(picker.platform.as_mut(), MenuBarIcon::Fixed);
        assert_eq!(glyph(&picker), TrayGlyph::Mark);
        picker.model.sync_tray(picker.platform.as_mut());
        assert!(matches!(
            picker.tray_effect(),
            SystemEffect::SetTray(TrayGlyph::Mark, _)
        ));
        assert!(matches!(
            picker.alert_effect(),
            SystemEffect::SetAlerts(MIC_ALERT)
        ));
        assert!(picker.model.problem.is_none());
    }

    #[test]
    fn hardware_key_toggle_persists_without_clearing_audio_errors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        let mut picker = Root::with_priorities(Ok(path.clone()));
        picker.model.problem = Some("Audio issue".into());
        picker.model.toggle_hardware_keys(picker.platform.as_mut());
        assert!(Priorities::load(&path).unwrap().hardware_keys);
        assert_eq!(picker.model.key_access, KeyAccess::Needed);
        assert_eq!(picker.model.problem.as_deref(), Some("Audio issue"));
        picker.model.toggle_hardware_keys(picker.platform.as_mut());
        assert!(!Priorities::load(&path).unwrap().hardware_keys);
        assert_eq!(picker.model.key_access, KeyAccess::Off);
    }

    #[test]
    fn hardware_volume_does_not_replace_a_pending_drag() {
        let mut picker = Root::preview();
        picker.model.fixture_external_default(picker.platform.as_mut());
        let device = picker.controlled_device(Direction::Output).unwrap().clone();
        let outcome = || Outcome::Volume {
            device: device.id,
            uid: device.uid.clone(),
            volume: Some(0.75),
            muted: None,
        };
        picker.dispatch(
            Msg::Volume(Direction::Output, 0.65, VolumeGesture::Drag),
            Frame::default(),
        );
        assert!(
            !picker
                .model
                .media_key_applied(picker.platform.as_mut(), outcome())
        );
        picker.dispatch(
            Msg::Volume(Direction::Output, 0.65, VolumeGesture::Finish),
            Frame::default(),
        );
        assert!(
            picker
                .model
                .media_key_applied(picker.platform.as_mut(), outcome())
        );
        assert_eq!(picker.controls(Direction::Output).volume, Control::Known(0.75));
        assert_eq!(picker.controls(Direction::Output).muted, Control::Known(false));
    }

    #[test]
    fn hardware_keys_control_ddc_audio_before_the_first_volume_read() {
        let mut picker = Root::preview();
        picker.preview_unknown_ddc_volume();
        picker.model.toggle_hardware_keys(picker.platform.as_mut());
        picker
            .model
            .allow_hardware_keys(picker.platform.as_mut(), &mut Step::default());
        picker
            .model
            .poll(picker.platform.as_mut(), 1.0, &mut Step::default());

        assert!(picker.model.key(
            picker.platform.as_mut(),
            &KeyInput {
                key: Key::Function(7),
                mods: Mods::default()
            },
            &mut Step::default()
        ));
        let controls = picker.controls(Direction::Output);
        assert_eq!(controls.muted, Control::Known(false));
        assert_eq!(controls.volume, Control::Unknown);

        assert!(picker.model.key(
            picker.platform.as_mut(),
            &KeyInput {
                key: Key::Function(5),
                mods: Mods::default()
            },
            &mut Step::default()
        ));
        assert_eq!(picker.controls(Direction::Output).volume, Control::Known(0.0));
        assert!(picker.model.key(
            picker.platform.as_mut(),
            &KeyInput {
                key: Key::Function(6),
                mods: Mods::default()
            },
            &mut Step::default()
        ));
        assert_eq!(
            picker.controls(Direction::Output).volume,
            Control::Known(1.0 / 16.0)
        );
    }

    #[test]
    fn hardware_key_errors_follow_the_affected_control() {
        let mut picker = Root::preview();
        assert!(picker.model.media_key_applied(
            picker.platform.as_mut(),
            Outcome::Failed {
                brightness: true,
                message: "Display issue".into()
            }
        ));
        assert!(picker.model.media_key_applied(
            picker.platform.as_mut(),
            Outcome::Failed {
                brightness: false,
                message: "Audio issue".into()
            }
        ));
        assert_eq!(picker.model.displays.issue.as_deref(), Some("Display issue"));
        assert_eq!(picker.model.problem.as_deref(), Some("Audio issue"));
        assert_eq!(picker.model.key_access, KeyAccess::Off);
    }

    #[test]
    fn fixture_access_grant_completes_on_poll() {
        let mut picker = Root::preview();
        let mut tx = Step::default();
        picker.model.toggle_hardware_keys(picker.platform.as_mut());
        picker
            .model
            .allow_hardware_keys(picker.platform.as_mut(), &mut tx);
        assert!(!picker.model.poll(picker.platform.as_mut(), 0.2, &mut tx));
        assert_eq!(picker.model.key_access, KeyAccess::Needed);
        assert!(picker.model.poll(picker.platform.as_mut(), 0.3, &mut tx));
        assert_eq!(picker.model.key_access, KeyAccess::Active);
    }

    #[test]
    fn open_preview_selects_the_in_use_output() {
        let picker = Root::preview();
        let selected = picker.visible_devices()[picker.model.selected];
        assert_eq!(Some(selected), picker.controlled_device(Direction::Output));
        assert!(matches!(picker.row_state(selected), RowState::InUse));
    }

    #[test]
    fn row_states_keep_the_active_hidden_route_and_share_bluetooth_failures() {
        let mut picker = Root::preview();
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
            .model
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
        let mut picker = Root::with_priorities(Ok(path.clone()));
        picker
            .model
            .update_devices(picker.platform.as_mut(), Root::preview().model.devices);
        picker
            .model
            .toggle_displays(picker.platform.as_mut(), &mut Step::default());
        assert!(picker.model.priorities.displays_open);
        assert!(picker.priority_error().is_some());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);

        picker.model.toggle_compact_rows(picker.platform.as_mut());
        assert!(Priorities::load(&path).unwrap().compact_rows);
        assert!(picker.priority_error().is_none());
        assert_eq!(std::fs::read(&old_backup).unwrap(), b"older backup");
        assert_eq!(
            std::fs::read(dir.path().join("priorities.json.bad-2")).unwrap(),
            original
        );
        let saved = std::fs::read(&path).unwrap();
        let mut devices = picker.model.devices.clone();
        let headset = devices.iter_mut().find(|device| device.bluetooth).unwrap();
        headset.name = "Renamed headset".into();
        picker.model.update_devices(picker.platform.as_mut(), devices);
        assert_eq!(std::fs::read(&path).unwrap(), saved);
        picker.model.toggle_compact_rows(picker.platform.as_mut());
        assert!(!Priorities::load(&path).unwrap().compact_rows);
        assert_eq!(dir.path().read_dir().unwrap().count(), 3);
    }

    #[test]
    fn failed_backup_preserves_the_load_error_and_leaves_settings_unmodified() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("priorities.json");
        std::fs::create_dir(&path).unwrap();
        let mut picker = Root::with_priorities(Ok(path.clone()));
        picker.model.toggle_compact_rows(picker.platform.as_mut());
        assert!(path.is_dir());
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
        assert!(!picker.model.priorities.compact_rows);
        assert!(picker.priority_error().is_some());
        assert!(picker.model.problem.is_some());
    }

    #[test]
    fn restores_first_available_output_when_system_selects_a_lower_priority() {
        let mut picker = Root::preview();
        let (first_output, second_output) = {
            let mut outputs = picker
                .model
                .devices
                .iter()
                .filter(|device| device.direction == Direction::Output);
            (outputs.next().unwrap().id, outputs.next().unwrap().id)
        };
        let order = picker.model.devices.iter().map(device_key).collect::<Vec<_>>();
        picker
            .model
            .mark_active(picker.platform.as_mut(), second_output, Direction::Output);
        picker.model.toggle_automatic(picker.platform.as_mut());
        assert_eq!(
            picker.controlled_device(Direction::Output).unwrap().id,
            first_output
        );
        assert!(picker.model.devices.iter().map(device_key).eq(order));
    }

    fn click_frame() -> Frame<'static> {
        Frame {
            pointer: true,
            ..Frame::default()
        }
    }

    fn output_keys(picker: &Root) -> (String, String) {
        let mut outputs = picker
            .model
            .devices
            .iter()
            .filter(|device| device.direction == Direction::Output);
        (
            device_key(outputs.next().unwrap()),
            device_key(outputs.next().unwrap()),
        )
    }

    #[test]
    fn clicking_a_connected_row_sets_the_default_and_keeps_the_priority_order() {
        for automatic in [true, false] {
            let mut picker = Root::preview();
            picker.model.priorities.automatic = automatic;
            let (first, second) = output_keys(&picker);
            let order = picker.model.devices.iter().map(device_key).collect::<Vec<_>>();
            picker.dispatch(Msg::SelectAfterClick(second.clone()), click_frame());
            let current = picker.controlled_device(Direction::Output).unwrap();
            assert_eq!(device_key(current), second);
            assert_ne!(device_key(current), first);
            assert!(picker.model.devices.iter().map(device_key).eq(order));
        }
    }

    #[test]
    fn clicking_a_row_keeps_the_panel_open_but_return_closes_it() {
        let (mut picker, calls) = recording_picker();
        let (_, second) = output_keys(&picker);
        picker.dispatch(Msg::SelectAfterClick(second.clone()), click_frame());
        assert!(calls.borrow().contains(&"select"));
        assert!(picker.shown);
        assert!(!calls.borrow().contains(&"hide"));

        let (first, _) = output_keys(&picker);
        picker.model.select_device(&first);
        picker
            .model
            .choose(picker.platform.as_mut(), &mut Step::default());
        assert!(!picker.shown);
        assert!(calls.borrow().contains(&"hide"));
    }

    #[test]
    fn a_clicked_default_survives_device_updates_until_the_devices_change() {
        let mut picker = Root::preview();
        picker.model.priorities.automatic = true;
        let (first, second) = output_keys(&picker);
        picker.dispatch(Msg::SelectAfterClick(second.clone()), click_frame());
        let snapshot = picker.model.devices.clone();
        picker
            .model
            .update_devices(picker.platform.as_mut(), snapshot.clone());
        assert_eq!(
            device_key(picker.controlled_device(Direction::Output).unwrap()),
            second
        );

        let mut unplugged = snapshot;
        unplugged
            .iter_mut()
            .filter(|device| device.direction == Direction::Output)
            .filter(|device| device_key(device) != first && device_key(device) != second)
            .for_each(|device| device.available = false);
        picker.model.update_devices(picker.platform.as_mut(), unplugged);
        assert_eq!(
            device_key(picker.controlled_device(Direction::Output).unwrap()),
            first
        );
    }

    #[test]
    fn a_held_default_is_restored_when_the_system_changes_it() {
        let mut picker = Root::preview();
        picker.model.priorities.automatic = true;
        let (first, second) = output_keys(&picker);
        picker.dispatch(Msg::SelectAfterClick(second.clone()), click_frame());
        let first_id = picker
            .model
            .devices
            .iter()
            .find(|device| device_key(device) == first)
            .unwrap()
            .id;
        picker
            .model
            .mark_active(picker.platform.as_mut(), first_id, Direction::Output);
        let snapshot = picker.model.devices.clone();
        picker.model.update_devices(picker.platform.as_mut(), snapshot);
        assert_eq!(
            device_key(picker.controlled_device(Direction::Output).unwrap()),
            second
        );
    }

    #[test]
    fn clicking_an_inactive_row_focuses_the_device_list() {
        let mut picker = Root::preview();
        let (_, second) = output_keys(&picker);
        let (_, effects) = picker.dispatch(Msg::SelectAfterClick(second), click_frame());
        assert!(effects.contains(&UiEffect::Focus(DEVICE_LIST.into(), false)));
    }

    #[test]
    fn toggling_automatic_switching_and_reordering_release_a_clicked_default() {
        let mut picker = Root::preview();
        picker.model.priorities.automatic = true;
        let (first, second) = output_keys(&picker);
        picker.dispatch(Msg::SelectAfterClick(second.clone()), click_frame());
        picker.model.toggle_automatic(picker.platform.as_mut());
        picker.model.toggle_automatic(picker.platform.as_mut());
        assert_eq!(
            device_key(picker.controlled_device(Direction::Output).unwrap()),
            first
        );
    }

    #[test]
    fn clicking_the_current_default_does_not_switch_or_hold() {
        let mut picker = Root::preview();
        picker.model.priorities.automatic = true;
        let (first, _) = output_keys(&picker);
        picker.dispatch(Msg::SelectAfterClick(first.clone()), click_frame());
        assert!(picker.model.held.iter().all(Option::is_none));
        assert!(picker.model.pending_selection.is_some());
    }

    #[test]
    fn reconciles_both_defaults_and_keeps_manual_mode() {
        let mut picker = Root::preview();
        let mut snapshot = picker.model.devices.clone();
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
        picker
            .model
            .update_devices(picker.platform.as_mut(), snapshot.clone());
        assert_eq!(picker.model.devices, snapshot);
        picker.model.priorities.automatic = true;
        picker.model.update_devices(picker.platform.as_mut(), snapshot);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );
        assert_eq!(
            picker.controlled_device(Direction::Output).unwrap().name,
            "AirPods Pro"
        );
        assert!(
            !picker
                .model
                .update_devices(picker.platform.as_mut(), picker.model.devices.clone())
        );
    }

    #[test]
    fn group_visibility_hides_every_route_then_shows_them_all() {
        let mut picker = Root::preview();
        let mut devices = picker.model.devices.clone();
        let output = devices
            .iter()
            .find(|device| device.direction == Direction::Output)
            .expect("the preview has an output")
            .clone();
        let mut input = output.clone();
        input.id = 60;
        input.uid = format!("{}-input", output.uid);
        input.direction = Direction::Input;
        devices.push(input.clone());
        picker.model.update_devices(picker.platform.as_mut(), devices);
        let group = [output.clone(), input];
        picker.model.priorities.toggle_hidden(&group[0]);

        picker.dispatch(Msg::ToggleVisibilityGroup(output.name.clone()), Frame::default());
        assert!(group.iter().all(|device| !picker.is_hidden(device)));

        picker.dispatch(Msg::ToggleVisibilityGroup(output.name), Frame::default());
        assert!(group.iter().all(|device| picker.is_hidden(device)));
    }

    #[test]
    fn priority_skips_hidden_ineligible_and_closed_lid_rows_but_keeps_them_listed() {
        let mut picker = Root::preview();
        picker.model.priorities.automatic = true;
        picker.model.priorities.skip_closed_lid_mic = true;
        picker.model.lid_closed = true;
        let mut devices = picker.model.devices.clone();
        let hidden = &devices[2];
        assert_eq!(hidden.name, "AirPods Pro");
        picker.model.priorities.toggle_hidden(hidden);
        let mut hex = devices[1].clone();
        hex.id = 50;
        hex.uid = "hex-virtual".to_owned();
        hex.name = "Hex Microphone".to_owned();
        hex.can_be_default = false;
        devices.push(hex);
        picker.model.update_devices(picker.platform.as_mut(), devices);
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
        picker.model.update_lid(picker.platform.as_mut(), false);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );
    }

    #[test]
    fn closing_the_lid_skips_the_builtin_mic_without_automatic_switching() {
        let mut picker = Root::preview();
        picker.model.toggle_skip_closed_lid_mic(picker.platform.as_mut());
        picker.model.update_lid(picker.platform.as_mut(), true);
        assert!(!picker.model.priorities.automatic);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );

        let mic = "device-Input-MacBook Pro Microphone";
        picker.model.select_device(mic);
        let mut tx = Step::default();
        picker.model.choose(picker.platform.as_mut(), &mut tx);
        picker.model.double_click(picker.platform.as_mut(), mic, &mut tx);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );

        picker.model.update_lid(picker.platform.as_mut(), false);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );
    }

    #[test]
    fn closed_lid_keeps_the_builtin_mic_until_an_eligible_input_is_available() {
        let mut picker = Root::preview();
        let interface = picker
            .model
            .devices
            .iter_mut()
            .find(|device| device.name == "USB Audio Interface")
            .unwrap();
        picker.model.priorities.toggle_hidden(interface);
        interface.can_be_default = false;
        picker.model.toggle_skip_closed_lid_mic(picker.platform.as_mut());
        picker.model.update_lid(picker.platform.as_mut(), true);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );

        let mut devices = picker.model.devices.clone();
        let interface = devices
            .iter_mut()
            .find(|device| device.name == "USB Audio Interface")
            .unwrap();
        interface.can_be_default = true;
        picker
            .model
            .update_devices(picker.platform.as_mut(), devices.clone());
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );

        picker
            .model
            .toggle_device_visibility(picker.platform.as_mut(), "device-Input-USB Audio Interface");
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );
        assert!(!picker.model.update_devices(picker.platform.as_mut(), devices));
    }

    #[test]
    fn reordering_with_automatic_switching_off_replaces_only_a_lid_blocked_default() {
        let mut picker = Root::preview();
        picker.model.priorities.skip_closed_lid_mic = true;
        picker.model.lid_closed = true;
        let mut tx = Step::default();
        picker.model.move_device_priority(
            picker.platform.as_mut(),
            "device-Output-MacBook Pro Speakers",
            -1,
            &mut tx,
        );
        assert_eq!(
            picker.controlled_device(Direction::Output).unwrap().name,
            "AirPods Pro"
        );
        picker.model.move_device_priority(
            picker.platform.as_mut(),
            "device-Input-USB Audio Interface",
            -1,
            &mut tx,
        );
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );
    }

    #[test]
    fn closing_the_lid_keeps_the_builtin_mic_when_skipping_is_off() {
        let mut picker = Root::preview();
        picker.model.update_lid(picker.platform.as_mut(), true);
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "MacBook Pro Microphone"
        );
        picker.model.toggle_skip_closed_lid_mic(picker.platform.as_mut());
        assert_eq!(
            picker.controlled_device(Direction::Input).unwrap().name,
            "USB Audio Interface"
        );
    }

    #[test]
    fn legacy_dim_setting_enables_closed_lid_mic_skipping() {
        let priorities: Priorities = serde_json::from_str(r#"{"dim_closed_lid_mic":true}"#).unwrap();
        assert!(priorities.skip_closed_lid_mic);
    }

    #[test]
    fn selection_follows_bluetooth_identity_through_staggered_route_changes() {
        let mut picker = Root::preview();
        picker.preview_bluetooth();
        let output_key = "device-Output-Bluetooth:08-00-27-10-20-30";
        picker.model.select_device(output_key);
        picker.model.paired.push(types::BluetoothDevice {
            connected: false,
            address: "08-00-27-10-20-30".to_owned(),
            name: "Sony Headphones".to_owned(),
            has_input: true,
            has_output: true,
        });
        let mut snapshot: Vec<_> = picker
            .model
            .devices
            .iter()
            .filter(|device| device.available)
            .cloned()
            .collect();
        for (id, direction) in [(90, Direction::Input), (91, Direction::Output)] {
            snapshot.push(Device {
                id,
                uid: format!("08:00:27:10:20:30:{}", direction.label().to_ascii_lowercase()),
                name: "Sony Headphones".to_owned(),
                direction,
                active: false,
                available: true,
                can_be_default: true,
                bluetooth: true,
                built_in: false,
                supports_stereo_hfp: false,
            });
            picker
                .model
                .update_devices(picker.platform.as_mut(), snapshot.clone());
            assert_eq!(picker.selected_key().as_deref(), Some(output_key));
        }
        snapshot.retain(|device| device.id != 90);
        picker.model.update_devices(picker.platform.as_mut(), snapshot);
        assert_eq!(picker.selected_key().as_deref(), Some(output_key));
        assert_eq!(picker.visible_devices()[picker.model.selected].id, 91);
    }
}
