use crate::displays::{DisplayEffect, Write};
use crate::effects::ScriptAction;
use crate::effects::{
    AudioEffect, AudioReply, LoginItemStatus, MediaKeys, Platform, Probe, Receipt, SystemEffect,
    VolumeGesture, Window,
};
use crate::frame::{Key, KeyInput, Mods};
use crate::picker::Model;
use crate::update::{Status, UpdateEffect, Updates};
use crate::{
    bluetooth::Action,
    bluetooth::Request,
    media_keys::{
        self, KeyAccess, Outcome,
        policy::{self, Gate, Latch, MediaKey, Phase, Verdict},
    },
    priorities::PriorityFile,
};
use patchbay_types::{BluetoothDevice, Control, Controls, Device, Direction};
const FIXTURE_DDC_OUTPUT: &str = "Studio Display";
const FIXTURE_UPDATE: &str = "9.9.9";
const FIXTURE_DISPLAYS: [(u32, &str); 2] = [(1001, "studio"), (1002, "desk")];

pub type FixtureWindow = Box<dyn FnMut(Window) -> Option<f32>>;
pub(crate) struct FakePlatform {
    file: PriorityFile,
    window: Option<FixtureWindow>,
    controls: [Controls; 2],
    devices: [Option<Device>; 2],
    defaults: [Option<u32>; 2],
    dragging: [bool; 2],
    shown: bool,
    latch: Latch,
    login_item: LoginItemStatus,
    trusted: bool,
    trust_due: Option<f64>,
    connections: Vec<(String, Request, f64)>,
    updates: Updates,
}
impl FakePlatform {
    pub(crate) fn new(file: PriorityFile, window: Option<FixtureWindow>) -> Self {
        Self {
            file,
            window,
            controls: Default::default(),
            devices: Default::default(),
            defaults: [None; 2],
            dragging: [false; 2],
            shown: false,
            latch: Latch::default(),
            login_item: LoginItemStatus::NotRegistered,
            trusted: false,
            trust_due: None,
            connections: Vec::new(),
            updates: Updates {
                status: Status::Current,
                download_only: false,
            },
        }
    }

    fn grant_access(&mut self, now: f64) -> bool {
        if self.trust_due.is_some_and(|due| now >= due) {
            self.trust_due = None;
            self.trusted = true;
            true
        } else {
            false
        }
    }
    fn next_connection(&mut self, now: f64) -> Option<(String, Request)> {
        let i = self.connections.iter().position(|(_, _, due)| now >= *due)?;
        let (address, request, _) = self.connections.remove(i);
        Some((address, request))
    }
    fn media_key(
        &mut self,
        model: &Model,
        key: MediaKey,
        phase: Phase,
        mods: Mods,
    ) -> (bool, Option<Outcome>) {
        let controls = model.controls(Direction::Output);
        let device = model
            .controlled_device(Direction::Output)
            .filter(|device| device.uid == FIXTURE_DDC_OUTPUT)
            .cloned();
        let gate = (model.priorities.hardware_keys && self.trusted).then(|| Gate {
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
        match policy::decide(key, phase, step, None, gate.as_ref(), false, &mut self.latch) {
            Verdict::Pass => (false, None),
            Verdict::Swallow => (true, None),
            Verdict::Act(action) => {
                let outcome = match action {
                    policy::Action::Volume { up, step, .. } => device.map(|device| Outcome::Volume {
                        device: device.id,
                        uid: device.uid,
                        volume: Some(policy::next_level(
                            controls.volume.value().unwrap_or(media_keys::INITIAL_VOLUME),
                            up,
                            step,
                        )),
                        muted: controls.muted.value().map(|_| false),
                    }),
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
                            model.displays.level(uuid).map(|level| Outcome::Brightness {
                                uuid: (*uuid).to_owned(),
                                level: policy::next_level(level, up, step),
                            })
                        }),
                };
                (true, outcome)
            }
        }
    }

    fn complete_connection(routes: &[Device], address: &str, request: Request) -> Vec<Device> {
        let connected = matches!(request.action, Action::Connect(_));
        let mut devices = routes.to_vec();
        for route in &mut devices {
            if patchbay_types::address_from_audio_uid(&route.uid).as_deref() == Some(address) {
                route.available = connected;
                route.can_be_default = connected;
                route.active &= connected;
            }
        }
        devices
    }

    pub(crate) fn external_default(routes: &[Device]) -> Option<Vec<Device>> {
        let mut devices = routes.to_vec();
        let mut outputs = devices
            .iter_mut()
            .filter(|device| device.direction == Direction::Output);
        let external = outputs.rfind(|device| device.available && !device.active)?;
        let external_id = external.id;
        for device in devices
            .iter_mut()
            .filter(|device| device.direction == Direction::Output)
        {
            device.active = device.id == external_id;
        }
        Some(devices)
    }
}
impl Probe for FakePlatform {
    fn login_item_status(&self) -> LoginItemStatus {
        self.login_item
    }
    fn devices(&self) -> Option<Result<Vec<Device>, String>> {
        None
    }
    fn paired_devices(&self) -> Option<Vec<BluetoothDevice>> {
        None
    }
    fn lid_is_closed(&self) -> Option<bool> {
        None
    }
    fn default_device_id(&self, direction: Direction) -> Option<u32> {
        self.defaults[usize::from(direction == Direction::Output)]
    }
    fn native_controls(&self, device: &Device) -> Controls {
        self.controls[usize::from(device.direction == Direction::Output)]
    }
    fn updates(&self) -> Option<Updates> {
        Some(self.updates.clone())
    }
}
impl Platform for FakePlatform {
    fn preferences(&self) -> &PriorityFile {
        &self.file
    }
    fn poll_access(&mut self, now: f64) -> Option<KeyAccess> {
        self.grant_access(now).then_some(KeyAccess::Active)
    }
    fn poll_devices(&mut self, now: f64, current: &[Device]) -> Option<Vec<Device>> {
        self.next_connection(now)
            .map(|(a, r)| Self::complete_connection(current, &a, r))
    }
    fn scripted_key(&mut self, event: &KeyInput, phase: Phase, model: &Model) -> Option<ScriptAction> {
        if let Some(key) = fixture_media_key(&event.key) {
            let (handled, outcome) = self.media_key(model, key, phase, event.mods);
            return Some(outcome.map_or(ScriptAction::Handled(handled), ScriptAction::Outcome));
        }
        if phase != Phase::Down {
            return None;
        }
        match event.key {
            Key::Function(2) if self.login_item == LoginItemStatus::Enabled => {
                self.login_item = LoginItemStatus::RequiresApproval;
                Some(ScriptAction::Handled(true))
            }
            Key::Function(8) => Some(
                Self::external_default(model.devices())
                    .map_or(ScriptAction::Handled(true), ScriptAction::Devices),
            ),
            Key::Function(1) => Some(ScriptAction::TrayClick),
            Key::Function(9) => Some(ScriptAction::ToggleLid),
            Key::Function(10) => Some(ScriptAction::ToggleCommand),
            _ => None,
        }
    }
    fn perform(&mut self, e: SystemEffect<'_>) -> Result<Receipt, String> {
        let mut r = Receipt::default();
        match e {
            SystemEffect::SetOpenAtLogin(on) => {
                self.login_item = if on {
                    LoginItemStatus::Enabled
                } else {
                    LoginItemStatus::NotRegistered
                };
            }
            SystemEffect::OpenLoginItemsSettings => {}
            SystemEffect::SavePriorities(p) => self.file.save(p)?,
            SystemEffect::Window(w) => r.height = self.window.as_mut().and_then(|f| f(w)),
            SystemEffect::SelectDefault(d) => {
                self.defaults[usize::from(d.direction == Direction::Output)] = Some(d.id)
            }
            SystemEffect::Bluetooth {
                address,
                request,
                now,
            } => {
                let due = now + if self.window.is_some() { 1.5 } else { 0.45 };
                self.connections.push((address, request, due));
                r.wake = Some(due);
            }
            SystemEffect::MediaKeys(MediaKeys::SetWanted { on, .. }) => {
                r.access = Some(if !on {
                    KeyAccess::Off
                } else if self.trusted {
                    KeyAccess::Active
                } else {
                    KeyAccess::Needed
                })
            }
            SystemEffect::MediaKeys(MediaKeys::Allow(now)) => {
                self.trust_due = Some(now + 0.3);
                r.wake = self.trust_due;
            }
            SystemEffect::Update(UpdateEffect::Check) if self.updates.status.can_check() => {
                self.updates.status = Status::Ready(FIXTURE_UPDATE.into());
            }
            SystemEffect::Update(_)
            | SystemEffect::MediaKeys(MediaKeys::Recheck)
            | SystemEffect::SetAlerts(_)
            | SystemEffect::SetPanelOpacity(_)
            | SystemEffect::SetTray(..) => {}
        }
        Ok(r)
    }
    fn display_effect(&mut self, _: DisplayEffect) -> Result<(), Write> {
        Ok(())
    }
    fn audio_effect(&mut self, e: AudioEffect) -> AudioReply {
        let mut changed = true;
        match e {
            AudioEffect::Watch { devices, shown } => {
                self.shown = shown;
                for (i, d) in devices.iter().enumerate() {
                    if self.devices[i].as_ref().map(|d| (d.id, &d.uid)) != d.as_ref().map(|d| (d.id, &d.uid))
                    {
                        self.controls[i] = d.as_ref().map_or_else(Controls::default, |_| Controls {
                            volume: Control::Known(0.65),
                            muted: Control::Known(false),
                        });
                        self.dragging[i] = false;
                    }
                }
                self.devices = devices;
            }
            AudioEffect::Open => {
                self.shown = true;
                self.dragging = [false; 2];
            }
            AudioEffect::Close => self.shown = false,
            AudioEffect::FixtureControls(d, c) => self.controls[usize::from(d == Direction::Output)] = c,
            AudioEffect::SetVolume(d, v, gesture) => {
                let i = usize::from(d == Direction::Output);
                match gesture {
                    VolumeGesture::Drag => self.dragging[i] = true,
                    VolumeGesture::Finish => self.dragging[i] = false,
                    VolumeGesture::Set => {}
                }
                if v.is_finite() && self.controls[i].volume.is_available() {
                    let clamped = v.clamp(0.0, 1.0);
                    let level = if d == Direction::Output && clamped < 0.005 {
                        0.0
                    } else {
                        clamped
                    };
                    self.controls[i].volume = Control::Known(level);
                    if d == Direction::Output && self.controls[i].muted.is_available() {
                        self.controls[i].muted = Control::Known(level == 0.0);
                    }
                }
            }
            AudioEffect::ToggleMute(d) => {
                let c = &mut self.controls[usize::from(d == Direction::Output)];
                if c.muted.is_available() {
                    c.muted = Control::Known(!c.muted.value().unwrap_or(false));
                }
            }
            AudioEffect::HardwareVolume {
                device,
                uid,
                volume,
                muted,
            } => {
                changed = self.shown
                    && !self.dragging[1]
                    && self.devices[1]
                        .as_ref()
                        .is_some_and(|d| d.id == device && d.uid == uid);
                if changed {
                    self.controls[1].volume = Control::available(volume);
                    if let Some(m) = muted {
                        self.controls[1].muted = Control::Known(m);
                    }
                }
            }
            AudioEffect::Report(_) => changed = false,
        }
        AudioReply {
            controls: self.controls,
            changed,
            problem: None,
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
