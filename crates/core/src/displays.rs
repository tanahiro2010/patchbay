use device_switcher_types::display::{Display, Screen};
use device_switcher_types::modes::{ModeList, ModeTarget, Resolution, fixtures};

pub const HEADER: &str = "displays-header";
pub const RESOLUTION_PREFIX: &str = "resolution-";

pub struct DisplayLevel {
    pub display: Display,
    pub level: f32,
    previewing: bool,
    in_flight: bool,
    requested: Option<f32>,
}

#[derive(PartialEq, Eq)]
pub struct ScreenEntry {
    pub screen: Screen,
    pub modes: ModeList,
    pub pending: Option<Resolution>,
}

pub enum DisplayEffect {
    Start(u64),
    Stop,
    Write(Write),
}

pub enum Write {
    Brightness(Display, f32),
    Mode {
        id: u32,
        uuid: String,
        name: String,
        resolution: Resolution,
    },
}

#[derive(Default)]
pub struct DisplayPanel {
    pub ready: bool,
    pub levels: Vec<DisplayLevel>,
    pub screens: Vec<ScreenEntry>,
    pub issue: Option<String>,
    pub applying: bool,
    selected: Option<String>,
    session: u64,
    enabled: bool,
    active: bool,
    effects: Vec<DisplayEffect>,
}

impl DisplayPanel {
    pub(crate) fn live() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }

    pub(crate) fn take_effects(&mut self) -> Vec<DisplayEffect> {
        std::mem::take(&mut self.effects)
    }

    pub(crate) fn fixture() -> Self {
        Self {
            ready: true,
            levels: [
                ("studio", "Editing Monitor", 0.64),
                ("desk", "Desk Monitor", 0.31),
            ]
            .into_iter()
            .map(|(uuid, name, level)| DisplayLevel {
                display: Display {
                    uuid: uuid.to_owned(),
                    name: name.to_owned(),
                },
                level,
                previewing: false,
                in_flight: false,
                requested: None,
            })
            .collect(),
            screens: [
                (1001, "studio", "Editing Monitor", fixtures::ultrawide()),
                (1002, "desk", "Desk Monitor", fixtures::desk()),
            ]
            .into_iter()
            .map(|(id, uuid, name, modes)| ScreenEntry {
                screen: Screen {
                    id,
                    uuid: uuid.to_owned(),
                    name: name.to_owned(),
                    builtin: false,
                },
                modes,
                pending: None,
            })
            .collect(),
            ..Self::default()
        }
    }

    pub(crate) fn start(&mut self) {
        if !self.enabled || self.active {
            return;
        }
        self.issue = None;
        self.ready = false;
        self.session += 1;
        self.active = true;
        self.effects.push(DisplayEffect::Start(self.session));
    }

    pub(crate) fn refreshed(
        &mut self,
        session: u64,
        levels: Vec<(Display, f32)>,
        screens: Vec<(Screen, ModeList)>,
    ) -> bool {
        self.session == session && (self.refresh(levels) | self.refresh_screens(screens))
    }

    pub(crate) fn brightness_written(
        &mut self,
        session: u64,
        uuid: &str,
        result: Result<(), String>,
    ) {
        if self.session != session {
            return;
        }
        if let Some(entry) = self.entry(uuid) {
            entry.in_flight = false;
        }
        self.issue = result.err();
        self.send_requested(uuid);
    }

    pub(crate) fn stop(&mut self) {
        self.session += 1;
        let active = std::mem::take(&mut self.active);
        self.applying = false;
        for entry in &mut self.screens {
            entry.pending = None;
        }
        for entry in &mut self.levels {
            if let Some(value) = entry.requested.take()
                && active
            {
                self.effects.push(DisplayEffect::Write(Write::Brightness(
                    entry.display.clone(),
                    value,
                )));
            }
            entry.previewing = false;
            entry.in_flight = false;
        }
        if active {
            self.effects.push(DisplayEffect::Stop);
        }
    }

    fn refresh(&mut self, levels: Vec<(Display, f32)>) -> bool {
        let mut changed = !self.ready || levels.len() != self.levels.len();
        self.ready = true;
        self.levels = levels
            .into_iter()
            .enumerate()
            .map(|(index, (device, level))| {
                let old = self
                    .levels
                    .iter()
                    .find(|entry| entry.display.uuid == device.uuid);
                let requested = old.and_then(|entry| entry.requested);
                let in_flight = old.is_some_and(|entry| entry.in_flight);
                let previewing = old.is_some_and(|entry| entry.previewing);
                let level = old
                    .filter(|_| in_flight || requested.is_some() || previewing)
                    .map_or(level, |entry| entry.level);
                changed |= self.levels.get(index).is_none_or(|entry| {
                    entry.display.uuid != device.uuid
                        || entry.display.name != device.name
                        || entry.level != level
                });
                DisplayLevel {
                    display: device,
                    level,
                    previewing,
                    in_flight,
                    requested,
                }
            })
            .collect();
        changed
    }

    pub fn screen(&self, uuid: &str) -> Option<&ScreenEntry> {
        self.screens.iter().find(|entry| entry.screen.uuid == uuid)
    }

    pub fn level_for(&self, screen: &Screen) -> Option<&DisplayLevel> {
        self.levels.iter().find(|entry| screen.owns(&entry.display))
    }

    pub(crate) fn choose_resolution(&mut self, uuid: &str, resolution: Resolution) -> bool {
        if self.applying {
            return false;
        }
        let Some(entry) = self
            .screens
            .iter_mut()
            .find(|entry| entry.screen.uuid == uuid)
        else {
            return false;
        };
        if entry
            .modes
            .current
            .is_some_and(|current| current.resolution == resolution)
        {
            return false;
        }
        let Some(target) = entry
            .modes
            .choices
            .iter()
            .find(|choice| choice.target.resolution == resolution)
            .map(|choice| choice.target)
        else {
            return false;
        };
        self.issue = None;
        if self.active {
            let write = Write::Mode {
                id: entry.screen.id,
                uuid: entry.screen.uuid.clone(),
                name: entry.screen.name.clone(),
                resolution,
            };
            self.effects.push(DisplayEffect::Write(write));
            entry.pending = Some(resolution);
            self.applying = true;
        } else {
            entry.modes = std::mem::take(&mut entry.modes).with_current(target);
        }
        true
    }

    fn refresh_screens(&mut self, screens: Vec<(Screen, ModeList)>) -> bool {
        let screens = screens
            .into_iter()
            .map(|(screen, modes)| {
                let pending = self
                    .applying
                    .then(|| self.screen(&screen.uuid).and_then(|entry| entry.pending))
                    .flatten();
                ScreenEntry {
                    screen,
                    modes,
                    pending,
                }
            })
            .collect::<Vec<_>>();
        let changed = screens != self.screens;
        self.screens = screens;
        changed
    }

    pub(crate) fn resolution_applied(
        &mut self,
        session: u64,
        uuid: &str,
        name: &str,
        result: Result<ModeTarget, String>,
    ) -> bool {
        if self.session != session {
            return false;
        }
        self.applying = false;
        let entry = self
            .screens
            .iter_mut()
            .find(|entry| entry.screen.uuid == uuid);
        if let Some(entry) = entry {
            entry.pending = None;
            if let Ok(target) = result {
                entry.modes = std::mem::take(&mut entry.modes).with_current(target);
            }
        }
        match result {
            Ok(_) => true,
            Err(error) => {
                self.issue = Some(format!("{name}: {error}"));
                false
            }
        }
    }

    pub fn level(&self, uuid: &str) -> Option<f32> {
        self.levels
            .iter()
            .find(|entry| entry.display.uuid == uuid)
            .map(|entry| entry.level)
    }

    pub(crate) fn key_applied(&mut self, uuid: &str, level: f32) -> bool {
        let Some(entry) = self.entry(uuid).filter(|entry| {
            !entry.previewing
                && !entry.in_flight
                && entry.requested.is_none()
                && entry.level != level
        }) else {
            return false;
        };
        entry.level = level;
        true
    }

    pub(crate) fn select(&mut self, uuid: &str) {
        self.selected = Some(uuid.to_owned());
    }

    pub(crate) fn adjust_selected(&mut self, delta: f32) {
        let selected = self
            .selected
            .as_ref()
            .and_then(|uuid| self.levels.iter().find(|entry| entry.display.uuid == *uuid))
            .or_else(|| self.levels.first());
        if let Some(entry) = selected {
            self.set(&entry.display.uuid.clone(), entry.level + delta);
        }
    }

    fn entry(&mut self, uuid: &str) -> Option<&mut DisplayLevel> {
        self.levels
            .iter_mut()
            .find(|entry| entry.display.uuid == uuid)
    }

    pub(crate) fn preview(&mut self, uuid: &str, level: f32) {
        self.select(uuid);
        if let Some(entry) = self.entry(uuid) {
            entry.previewing = true;
        }
        self.set(uuid, level);
    }

    pub(crate) fn finish_drag(&mut self, uuid: &str, level: f32, original: f32, cancelled: bool) {
        if let Some(entry) = self.entry(uuid) {
            entry.previewing = false;
        }
        self.set(uuid, if cancelled { original } else { level });
    }

    pub(crate) fn set(&mut self, uuid: &str, level: f32) {
        if !level.is_finite() {
            return;
        }
        let level = level.clamp(0.0, 1.0);
        let Some(entry) = self.entry(uuid) else {
            return;
        };
        if entry.level == level {
            return;
        }
        entry.level = level;
        entry.requested = Some(level);
        self.send_requested(uuid);
    }

    pub(crate) fn write_failed(&mut self, write: Write) {
        if !self.active {
            return;
        }
        match write {
            Write::Brightness(display, _) => {
                if let Some(entry) = self.entry(&display.uuid) {
                    entry.in_flight = false;
                }
                self.issue = Some("Display controls are unavailable".into());
            }
            Write::Mode { uuid, name, .. } => {
                self.resolution_applied(
                    self.session,
                    &uuid,
                    &name,
                    Err("Display controls are unavailable".into()),
                );
            }
        }
    }

    fn send_requested(&mut self, uuid: &str) {
        let active = self.active;
        let Some(entry) = self.entry(uuid).filter(|entry| !entry.in_flight) else {
            return;
        };
        let Some(level) = entry.requested.take() else {
            return;
        };
        if active {
            entry.in_flight = true;
            let write = Write::Brightness(entry.display.clone(), level);
            self.effects.push(DisplayEffect::Write(write));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembered_displays_start_a_worker_on_each_panel_open() {
        let mut panel = DisplayPanel::live();
        for _ in 0..2 {
            panel.start();
            assert!(matches!(
                panel.take_effects().as_slice(),
                [DisplayEffect::Start(_)]
            ));
            panel.stop();
            assert!(matches!(
                panel.take_effects().as_slice(),
                [DisplayEffect::Stop]
            ));
        }
    }

    #[test]
    fn a_hardware_key_result_does_not_replace_a_pending_brightness_drag() {
        let mut panel = DisplayPanel::fixture();
        assert!(panel.key_applied("studio", 0.75));
        assert!(!panel.key_applied("missing", 0.75));
        let entry = panel.entry("studio").unwrap();
        entry.previewing = true;
        assert!(!panel.key_applied("studio", 0.5));
        let entry = panel.entry("studio").unwrap();
        entry.previewing = false;
        entry.in_flight = true;
        assert!(!panel.key_applied("studio", 0.5));
        let entry = panel.entry("studio").unwrap();
        entry.in_flight = false;
        entry.requested = Some(0.8);
        assert!(!panel.key_applied("studio", 0.5));
        assert_eq!(panel.level("studio"), Some(0.75));
    }

    #[test]
    fn brightness_drag_writes_live_and_coalesces_to_the_latest_level() {
        let mut panel = DisplayPanel::fixture();
        panel.active = true;

        panel.preview("studio", 0.7);
        let DisplayEffect::Write(Write::Brightness(device, level)) =
            panel.take_effects().pop().unwrap()
        else {
            panic!("expected a brightness write");
        };
        assert_eq!(level, 0.7);
        assert_eq!(device.uuid, "studio");
        panel.preview("studio", 0.8);
        panel.finish_drag("studio", 0.9, 0.64, false);
        assert!(panel.take_effects().is_empty());
        panel.refresh(vec![(device, 0.7)]);
        assert_eq!(panel.level("studio"), Some(0.9));

        panel.entry("studio").unwrap().in_flight = false;
        panel.send_requested("studio");
        assert!(
            matches!(panel.take_effects().pop(), Some(DisplayEffect::Write(Write::Brightness(_, level))) if level == 0.9)
        );
        assert!(panel.take_effects().is_empty());
    }

    #[test]
    fn closing_flushes_the_latest_brightness_before_stopping_the_worker() {
        let mut panel = DisplayPanel::fixture();
        panel.active = true;
        panel.preview("studio", 0.7);
        panel.take_effects();
        panel.preview("studio", 0.8);
        panel.stop();
        assert!(matches!(panel.take_effects().as_slice(), [
            DisplayEffect::Write(Write::Brightness(display, level)),
            DisplayEffect::Stop,
        ] if display.uuid == "studio" && *level == 0.8));
    }

    #[test]
    fn rejected_mode_write_releases_the_screen_for_another_choice() {
        let mut panel = DisplayPanel::fixture();
        panel.active = true;
        let resolution = Resolution::parse(SCALED_RESOLUTION).unwrap();
        assert!(panel.choose_resolution("studio", resolution));
        let Some(DisplayEffect::Write(write)) = panel.take_effects().pop() else {
            panic!("expected a mode write")
        };
        panel.write_failed(write);
        assert_eq!(
            panel.issue.as_deref(),
            Some("Editing Monitor: Display controls are unavailable")
        );
        assert!(panel.screen("studio").unwrap().pending.is_none());
        assert!(panel.choose_resolution("studio", resolution));
    }

    const DEFAULT_RESOLUTION: &str = "3072x1280@6144x2560";
    const SCALED_RESOLUTION: &str = "3360x1400@6720x2800";

    #[test]
    fn fixture_choose_updates_current_without_sender() {
        let mut panel = DisplayPanel::fixture();
        assert!(!panel.choose_resolution("studio", Resolution::parse(DEFAULT_RESOLUTION).unwrap()));
        let resolution = Resolution::parse(SCALED_RESOLUTION).unwrap();
        assert!(panel.choose_resolution("studio", resolution));
        let entry = panel.screen("studio").unwrap();
        assert_eq!(
            entry.modes.current_choice().unwrap().target.resolution,
            resolution
        );
        assert_eq!(entry.modes.current.unwrap().resolution, resolution);
        assert_eq!(entry.pending, None);
        assert!(!panel.applying);
    }

    #[test]
    fn choose_ignored_while_applying() {
        let mut panel = DisplayPanel::fixture();
        panel.active = true;
        let resolution = Resolution::parse(SCALED_RESOLUTION).unwrap();
        assert!(panel.choose_resolution("studio", resolution));
        assert!(
            !panel.choose_resolution("studio", Resolution::parse("3840x1600@7680x3200").unwrap())
        );
        assert!(matches!(
            panel.take_effects().pop(),
            Some(DisplayEffect::Write(Write::Mode { id: 1001, uuid, name, resolution: target }))
                if uuid == "studio" && name == "Editing Monitor" && target == resolution
        ));
        assert!(panel.take_effects().is_empty());
    }

    #[test]
    fn failed_apply_sets_named_issue_and_clears_pending() {
        let mut panel = DisplayPanel::fixture();
        panel.active = true;
        assert!(panel.choose_resolution("studio", Resolution::parse(SCALED_RESOLUTION).unwrap()));
        assert!(!panel.resolution_applied(
            panel.session,
            "studio",
            "Editing Monitor",
            Err("Display is busy".to_owned())
        ));
        assert_eq!(
            panel.issue.as_deref(),
            Some("Editing Monitor: Display is busy")
        );
        assert_eq!(panel.screen("studio").unwrap().pending, None);
        assert!(!panel.applying);
    }

    #[test]
    fn refresh_screens_keeps_pending_while_applying() {
        let mut panel = DisplayPanel::fixture();
        panel.active = true;
        let resolution = Resolution::parse(SCALED_RESOLUTION).unwrap();
        assert!(panel.choose_resolution("studio", resolution));
        let mut refreshed = panel
            .screens
            .iter()
            .map(|entry| (entry.screen.clone(), entry.modes.clone()))
            .collect::<Vec<_>>();
        refreshed.reverse();
        assert!(panel.refresh_screens(refreshed));
        assert_eq!(panel.screen("studio").unwrap().pending, Some(resolution));
        assert_eq!(panel.screen("desk").unwrap().pending, None);
    }

    #[test]
    fn stale_session_result_ignored() {
        let mut panel = DisplayPanel::fixture();
        panel.active = true;
        let resolution = Resolution::parse(SCALED_RESOLUTION).unwrap();
        assert!(panel.choose_resolution("studio", resolution));
        let old_session = panel.session;
        panel.stop();
        assert!(!panel.applying);
        assert_eq!(panel.screen("studio").unwrap().pending, None);

        panel.active = true;
        assert!(panel.choose_resolution("studio", resolution));
        let target = panel
            .screen("studio")
            .unwrap()
            .modes
            .choices
            .iter()
            .find(|choice| choice.target.resolution == resolution)
            .unwrap()
            .target;
        assert!(!panel.resolution_applied(old_session, "studio", "Editing Monitor", Ok(target)));
        assert!(panel.applying);
        assert_eq!(panel.issue, None);
        let entry = panel.screen("studio").unwrap();
        assert_eq!(entry.pending, Some(resolution));
        assert_ne!(entry.modes.current, Some(target));
    }
}
