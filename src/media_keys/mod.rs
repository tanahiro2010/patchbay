pub mod access;
pub mod policy;
mod tap;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, OnceLock, RwLock};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

use device_switcher_display::{self as display, Display, DisplayWatcher};
use rune::AppHandle;

use crate::audio::{self, Control, Device, Direction};
use crate::picker::Picker;

use self::access::TrustWatcher;
use self::policy::{Action, Gate, Step, next_level};
use self::tap::{Tap, TapError};

const REFRESH_DELAY: Duration = Duration::from_millis(300);
const RECONFIGURE_DELAY: Duration = Duration::from_secs(1);
const TRUST_DELAY: Duration = Duration::from_millis(250);
const RETRY_DELAY: Duration = Duration::from_secs(2);
const MAX_LEVEL_AGE: Duration = Duration::from_secs(5);
pub const TAP_ERROR: &str = "Couldn't watch the hardware keys";
pub const INITIAL_VOLUME: f32 = 0.0;

pub struct MediaKeys {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    _trust: Option<TrustWatcher>,
    _displays: Option<DisplayWatcher>,
}

struct PublishedGate {
    gate: Gate,
    revision: u64,
}

struct Shared {
    gate: RwLock<Option<PublishedGate>>,
    revision: AtomicU64,
    reconfiguring: AtomicBool,
    poisoned: AtomicBool,
    tap_disabled: AtomicBool,
    sender: Sender<Command>,
    actions: SyncSender<QueuedAction>,
    worker: OnceLock<Thread>,
}

impl Shared {
    fn disarm(&self) -> u64 {
        self.revision.fetch_add(1, Ordering::AcqRel).wrapping_add(1)
    }

    fn is_current(&self, state: &PublishedGate) -> bool {
        state.revision == self.revision.load(Ordering::Acquire)
    }

    fn send(&self, command: Command) -> bool {
        if self.sender.send(command).is_err() {
            return false;
        }
        self.wake();
        true
    }

    fn wake(&self) {
        if let Some(worker) = self.worker.get() {
            worker.unpark();
        }
    }
}

#[derive(Clone)]
pub struct Handle(Arc<Shared>);

impl Handle {
    pub fn set_wanted(&self, on: bool, prompt: bool) -> bool {
        self.0.disarm();
        self.0.send(Command::SetWanted { on, prompt })
    }

    pub fn refresh(&self) {
        self.0.disarm();
        self.0.send(Command::Refresh);
    }

    pub fn recheck_trust(&self) {
        self.0.send(Command::RecheckTrust);
    }

    pub fn allow(&self) -> bool {
        self.0.send(Command::OpenSettings)
    }
}

enum Command {
    Refresh,
    ReconfigureEnd,
    SetWanted { on: bool, prompt: bool },
    RecheckTrust,
    OpenSettings,
    Quit,
}

struct QueuedAction {
    revision: u64,
    action: Action,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum KeyAccess {
    #[default]
    Off,
    Needed,
    Active,
    Failed(String),
}

pub enum Outcome {
    Volume {
        device: u32,
        uid: String,
        volume: Option<f32>,
        muted: Option<bool>,
    },
    Brightness {
        uuid: String,
        level: f32,
    },
    Failed {
        brightness: bool,
        message: String,
    },
}

impl MediaKeys {
    pub fn start(picker: AppHandle<Picker>) -> Self {
        let (sender, commands) = mpsc::channel();
        let (action_sender, actions) = mpsc::sync_channel(128);
        let shared = Arc::new(Shared {
            gate: RwLock::default(),
            revision: AtomicU64::new(0),
            reconfiguring: AtomicBool::new(false),
            poisoned: AtomicBool::new(false),
            tap_disabled: AtomicBool::new(false),
            sender,
            actions: action_sender,
            worker: OnceLock::new(),
        });
        let displays = DisplayWatcher::new({
            let shared = shared.clone();
            move |begin| {
                shared.reconfiguring.store(begin, Ordering::Release);
                shared.disarm();
                if !begin {
                    shared.send(Command::ReconfigureEnd);
                }
            }
        })
        .ok();
        let watch_displays = displays.is_some();
        let worker = thread::Builder::new()
            .name("media-keys-ddc".to_owned())
            .spawn({
                let shared = shared.clone();
                move || Worker::new(shared, picker, watch_displays).run(commands, actions)
            })
            .ok();
        if let Some(worker) = &worker {
            let _ = shared.worker.set(worker.thread().clone());
        }
        let trust = TrustWatcher::new({
            let shared = shared.clone();
            move || {
                shared.send(Command::RecheckTrust);
            }
        });
        Self {
            shared,
            worker,
            _trust: trust,
            _displays: displays,
        }
    }

    pub fn handle(&self) -> Handle {
        Handle(self.shared.clone())
    }
}

impl Drop for MediaKeys {
    fn drop(&mut self) {
        self.shared.disarm();
        self.shared.send(Command::Quit);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

type Steps = Vec<(bool, Step)>;

#[derive(Default)]
struct AudioSteps {
    volume: Steps,
    toggle_mute: bool,
}

impl AudioSteps {
    fn muted_after(&self, muted: bool) -> bool {
        (self.volume.is_empty() && muted) ^ self.toggle_mute
    }
}

#[derive(Default)]
struct Batch {
    audio: HashMap<u32, AudioSteps>,
    brightness: HashMap<u32, Steps>,
}

fn fold(actions: impl IntoIterator<Item = Action>) -> Batch {
    let mut batch = Batch::default();
    for action in actions {
        match action {
            Action::Volume { device, up, step } => {
                let steps = batch.audio.entry(device).or_default();
                steps.volume.push((up, step));
                steps.toggle_mute = false;
            }
            Action::ToggleMute { device } => {
                batch.audio.entry(device).or_default().toggle_mute ^= true;
            }
            Action::Brightness { display, up, step } => {
                batch
                    .brightness
                    .entry(display)
                    .or_default()
                    .push((up, step));
            }
        }
    }
    batch
        .audio
        .retain(|_, steps| !steps.volume.is_empty() || steps.toggle_mute);
    batch
}

fn stepped(level: f32, steps: Steps) -> f32 {
    steps
        .into_iter()
        .fold(level, |level, (up, step)| next_level(level, up, step))
}

fn stepped_volume(volume: Option<f32>, steps: Steps) -> f32 {
    stepped(volume.unwrap_or(INITIAL_VOLUME), steps)
}

struct Level<T> {
    display: Display,
    value: T,
    generation: u64,
    read_at: Instant,
}

impl<T: Copy> Level<T> {
    fn read(display: Display, read: impl FnOnce(&Display) -> Option<T>) -> Option<Self> {
        let generation = display::write_generation();
        Some(Self {
            value: read(&display)?,
            display,
            generation,
            read_at: Instant::now(),
        })
    }

    fn stale(&self) -> bool {
        self.generation != display::write_generation() || self.read_at.elapsed() >= MAX_LEVEL_AGE
    }

    fn did_write(&mut self, value: T) {
        self.value = value;
        self.generation = self.generation.wrapping_add(1);
    }
}

struct Route {
    device: Device,
    level: Level<Option<f32>>,
    muted: Control<bool>,
}

struct Worker {
    shared: Arc<Shared>,
    picker: AppHandle<Picker>,
    wanted: bool,
    tap: Option<Tap>,
    route: Option<Route>,
    displays: HashMap<u32, Level<f32>>,
    watch_displays: bool,
    refresh_at: Option<Instant>,
    trust_at: Option<Instant>,
    settle_until: Option<Instant>,
}

impl Worker {
    fn new(shared: Arc<Shared>, picker: AppHandle<Picker>, watch_displays: bool) -> Self {
        Self {
            shared,
            picker,
            wanted: false,
            tap: None,
            route: None,
            displays: HashMap::new(),
            watch_displays,
            refresh_at: None,
            trust_at: None,
            settle_until: None,
        }
    }

    fn run(mut self, commands: Receiver<Command>, actions: Receiver<QueuedAction>) {
        loop {
            for command in commands.try_iter() {
                match command {
                    Command::Quit => return,
                    Command::SetWanted { on, prompt } => {
                        self.wanted = on;
                        self.check_trust(prompt);
                    }
                    Command::RecheckTrust => self.trust_at = Some(Instant::now() + TRUST_DELAY),
                    Command::Refresh => self.schedule_refresh(REFRESH_DELAY),
                    Command::ReconfigureEnd => {
                        self.settle_until = Some(Instant::now() + RECONFIGURE_DELAY);
                        self.schedule_refresh(RECONFIGURE_DELAY);
                    }
                    Command::OpenSettings if self.wanted => {
                        if let Err(error) = access::open_settings() {
                            self.report_access(KeyAccess::Failed(error));
                        } else {
                            self.trust_at = Some(Instant::now() + TRUST_DELAY);
                        }
                    }
                    Command::OpenSettings => {}
                }
            }
            if self.shared.tap_disabled.swap(false, Ordering::AcqRel) {
                self.trust_at = Some(Instant::now() + TRUST_DELAY);
            }
            if self.tap.is_some() && self.shared.poisoned.load(Ordering::Acquire) {
                self.check_trust(false);
            }
            let now = Instant::now();
            if self.trust_at.is_some_and(|deadline| now >= deadline) {
                self.trust_at = None;
                self.check_trust(false);
            }
            if self.refresh_at.is_some_and(|deadline| now >= deadline) {
                self.refresh_at = None;
                self.refresh();
            }
            let mut queued = actions.try_iter().take(128).peekable();
            if queued.peek().is_some() {
                self.apply(&mut queued);
                continue;
            }
            if let Some(deadline) = [self.refresh_at, self.trust_at].into_iter().flatten().min() {
                thread::park_timeout(deadline.saturating_duration_since(Instant::now()));
            } else {
                thread::park();
            }
        }
    }

    fn check_trust(&mut self, prompt: bool) {
        let access = if !self.wanted {
            KeyAccess::Off
        } else if !access::trusted() {
            if prompt {
                access::prompt();
            }
            KeyAccess::Needed
        } else if self.shared.poisoned.load(Ordering::Acquire) || !self.watch_displays {
            KeyAccess::Failed(TAP_ERROR.to_owned())
        } else if let Some(tap) = &self.tap {
            tap.enable();
            if self.revision().is_none() {
                self.schedule_refresh(REFRESH_DELAY);
            }
            KeyAccess::Active
        } else {
            match Tap::start(self.shared.clone()) {
                Ok(tap) => {
                    self.tap = Some(tap);
                    self.schedule_refresh(REFRESH_DELAY);
                    KeyAccess::Active
                }
                Err(TapError::NotTrusted) => KeyAccess::Needed,
                Err(TapError::Create) => KeyAccess::Failed(TAP_ERROR.to_owned()),
            }
        };
        if access != KeyAccess::Active {
            self.shared.disarm();
            self.tap = None;
            self.route = None;
            self.displays.clear();
        }
        self.report_access(access);
    }

    fn report_access(&self, access: KeyAccess) {
        self.picker
            .update_if(move |picker, tx| picker.media_keys_status(access, tx));
    }

    fn schedule_refresh(&mut self, delay: Duration) {
        let deadline = Instant::now() + delay;
        self.refresh_at = Some(
            self.settle_until
                .map_or(deadline, |settled| deadline.max(settled)),
        );
    }

    fn refresh(&mut self) {
        let revision = self.shared.disarm();
        self.route = None;
        self.displays.clear();
        if self.tap.is_none() || self.shared.reconfiguring.load(Ordering::Acquire) {
            return;
        }
        self.route = active_route();
        self.displays = display::ddc_display_ids()
            .into_iter()
            .filter_map(|(id, device)| {
                Level::read(device, display::brightness).map(|level| (id, level))
            })
            .collect();
        let gate = Gate {
            displays: self.displays.keys().copied().collect(),
            main_display: display::main_display_id(),
            ..self.route.as_ref().map_or_else(Gate::default, |route| {
                Gate::audio(
                    route.device.id,
                    Control::available(route.level.value),
                    route.muted,
                )
            })
        };
        if let Ok(mut state) = self.shared.gate.write()
            && self.shared.revision.load(Ordering::Acquire) == revision
            && !self.shared.reconfiguring.load(Ordering::Acquire)
        {
            *state = Some(PublishedGate { gate, revision });
        }
    }

    fn revision(&self) -> Option<u64> {
        if self.shared.reconfiguring.load(Ordering::Acquire)
            || self.shared.poisoned.load(Ordering::Acquire)
            || self.shared.tap_disabled.load(Ordering::Acquire)
        {
            return None;
        }
        let state = self.shared.gate.read().ok()?;
        state
            .as_ref()
            .filter(|state| self.shared.is_current(state))
            .map(|state| state.revision)
    }

    fn apply(&mut self, actions: impl Iterator<Item = QueuedAction>) {
        let revision = self.revision();
        let batch = fold(
            actions
                .filter_map(|queued| (revision == Some(queued.revision)).then_some(queued.action)),
        );
        let Some(revision) = revision else { return };
        if batch.audio.is_empty() && batch.brightness.is_empty() {
            return;
        }
        for (device, steps) in batch.audio {
            let Some(mut route) = self.route.take() else {
                continue;
            };
            if device != route.device.id {
                self.route = Some(route);
                continue;
            }
            if audio::default_device_id(Direction::Output) != Ok(device)
                || !audio::device_is_current(&route.device)
            {
                self.shared.disarm();
                self.schedule_refresh(REFRESH_DELAY);
                return;
            }
            match self.apply_audio(revision, &mut route, steps) {
                Ok(()) => self.route = Some(route),
                Err(message) => self.fail(false, device, message),
            }
        }
        for (id, steps) in batch.brightness {
            let Some(mut level) = self.displays.remove(&id) else {
                continue;
            };
            match self.apply_brightness(revision, &mut level, steps) {
                Ok(()) => {
                    self.displays.insert(id, level);
                }
                Err(message) => self.fail(true, id, message),
            }
        }
    }

    fn apply_audio(
        &mut self,
        revision: u64,
        route: &mut Route,
        steps: AudioSteps,
    ) -> Result<(), String> {
        if self.revision() != Some(revision) {
            return Ok(());
        }
        if route.level.stale() {
            route.level = read_volume(route.level.display.clone())
                .ok_or_else(|| "Display volume control is unavailable".to_owned())?;
            if route.muted.is_available() {
                route.muted = display::muted(&route.level.display);
                if !route.muted.is_available() {
                    if let Ok(mut state) = self.shared.gate.write()
                        && let Some(state) = state.as_mut()
                    {
                        state.gate.mute = false;
                    }
                    self.schedule_refresh(RETRY_DELAY);
                }
            }
        }
        if self.revision() != Some(revision) {
            return Ok(());
        }
        let muted_after = route
            .muted
            .is_available()
            .then(|| steps.muted_after(route.muted.value().unwrap_or(false)));
        let mut changed = false;
        let has_volume_steps = !steps.volume.is_empty();
        if has_volume_steps {
            let value = stepped_volume(route.level.value, steps.volume);
            if Some(value) != route.level.value && self.revision() == Some(revision) {
                display::set_volume(&route.level.display, value)?;
                route.level.did_write(Some(value));
                changed = true;
            }
        }
        if let Some(muted) = muted_after
            && (route.muted == Control::Known(!muted)
                || steps.toggle_mute && (has_volume_steps || route.muted == Control::Unknown))
            && self.revision() == Some(revision)
        {
            route.set_muted(muted)?;
            changed = true;
        }
        if changed {
            self.report(Outcome::Volume {
                device: route.device.id,
                uid: route.device.uid.clone(),
                volume: route.level.value,
                muted: route.muted.value(),
            });
        }
        Ok(())
    }

    fn apply_brightness(
        &self,
        revision: u64,
        level: &mut Level<f32>,
        steps: Steps,
    ) -> Result<(), String> {
        if self.revision() != Some(revision) {
            return Ok(());
        }
        if level.stale() {
            *level = Level::read(level.display.clone(), display::brightness)
                .ok_or_else(|| "Could not read the display brightness".to_owned())?;
        }
        let value = stepped(level.value, steps);
        if value != level.value && self.revision() == Some(revision) {
            display::set_brightness(&level.display, value)?;
            level.did_write(value);
            self.report(Outcome::Brightness {
                uuid: level.display.uuid.clone(),
                level: value,
            });
        }
        Ok(())
    }

    fn fail(&mut self, brightness: bool, id: u32, message: String) {
        if let Ok(mut state) = self.shared.gate.write()
            && let Some(PublishedGate { gate, .. }) = state.as_mut()
        {
            if brightness {
                gate.displays.retain(|candidate| *candidate != id);
            } else {
                gate.volume = None;
                gate.mute = false;
            }
        }
        self.report(Outcome::Failed {
            brightness,
            message,
        });
        self.schedule_refresh(RETRY_DELAY);
    }

    fn report(&self, outcome: Outcome) {
        self.picker
            .update_if(move |picker, _| picker.media_key_applied(outcome));
    }
}

impl Route {
    fn set_muted(&mut self, muted: bool) -> Result<(), String> {
        display::set_muted(&self.level.display, muted)?;
        self.muted = Control::Known(muted);
        self.level.did_write(self.level.value);
        Ok(())
    }
}

fn read_volume(display: Display) -> Option<Level<Option<f32>>> {
    Level::read(display, |display| {
        let volume = display::volume(display);
        volume.is_available().then_some(volume.value())
    })
}

fn active_route() -> Option<Route> {
    let device = audio::devices()
        .ok()?
        .into_iter()
        .find(|device| device.direction == Direction::Output && device.active)?;
    if audio::macos_controls_volume(&device) {
        return None;
    }
    let level = read_volume(audio::monitor_for_audio(&device).ok()?)?;
    let muted = if audio::macos_controls_mute(&device) {
        Control::Unavailable
    } else {
        display::muted(&level.display)
    };
    Some(Route {
        device,
        level,
        muted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_steps_start_at_zero_when_the_level_is_unknown() {
        assert_eq!(stepped_volume(None, vec![(false, Step::Coarse)]), 0.0);
        assert_eq!(stepped_volume(None, vec![(true, Step::Coarse)]), 1.0 / 16.0);
        assert_eq!(stepped_volume(None, vec![(true, Step::Fine)]), 1.0 / 64.0);
        assert_eq!(stepped_volume(Some(0.2), vec![(true, Step::Coarse)]), 0.25);
    }

    #[test]
    fn volume_repeats_fold_to_one_value_per_device() {
        let mut batch = fold(vec![
            Action::Volume {
                device: 1,
                up: true,
                step: Step::Fine
            };
            20
        ]);
        assert_eq!(batch.audio.len(), 1);
        assert_eq!(
            stepped(0.5, batch.audio.remove(&1).unwrap().volume),
            52.0 / 64.0
        );
    }

    #[test]
    fn mute_folds_by_parity() {
        assert!(fold([Action::ToggleMute { device: 1 }; 2]).audio.is_empty());
        let batch = fold([Action::ToggleMute { device: 1 }; 3]);
        assert!(batch.audio[&1].muted_after(false));
        assert!(!batch.audio[&1].muted_after(true));
    }

    #[test]
    fn only_mute_presses_after_the_last_volume_step_toggle_mute() {
        let toggle = Action::ToggleMute { device: 1 };
        let volume = Action::Volume {
            device: 1,
            up: true,
            step: Step::Coarse,
        };
        for (actions, expected) in [
            (&[toggle, volume][..], false),
            (&[volume, toggle][..], true),
            (&[toggle, volume, toggle][..], true),
        ] {
            let batch = fold(actions.iter().copied());
            for initially_muted in [false, true] {
                assert_eq!(
                    batch.audio[&1].muted_after(initially_muted),
                    expected,
                    "{actions:?} with initially_muted={initially_muted}"
                );
            }
        }
    }

    #[test]
    fn brightness_folds_per_display_in_press_order() {
        let mut batch = fold([
            Action::Brightness {
                display: 1,
                up: true,
                step: Step::Coarse,
            },
            Action::Brightness {
                display: 2,
                up: false,
                step: Step::Fine,
            },
            Action::Brightness {
                display: 1,
                up: true,
                step: Step::Fine,
            },
        ]);
        assert_eq!(batch.brightness.len(), 2);
        assert_eq!(
            stepped(0.5, batch.brightness.remove(&1).unwrap()),
            37.0 / 64.0
        );
        assert_eq!(
            stepped(0.5, batch.brightness.remove(&2).unwrap()),
            31.0 / 64.0
        );
    }
}
