use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use device_switcher_display::{self as display, Display};
use rune::AppHandle;

use crate::picker::Picker;

pub const HEADER: &str = "displays-header";

pub struct DisplayLevel {
    pub display: Display,
    pub level: f32,
    previewing: bool,
    in_flight: bool,
    requested: Option<f32>,
}

#[derive(Default)]
pub struct DisplayPanel {
    pub expanded: bool,
    pub ready: bool,
    pub levels: Vec<DisplayLevel>,
    pub issue: Option<String>,
    selected: Option<String>,
    session: u64,
    sender: Option<Sender<(Display, f32)>>,
}

impl DisplayPanel {
    pub fn fixture() -> Self {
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
            ..Self::default()
        }
    }

    pub fn start(&mut self, handle: AppHandle<Picker>) {
        if self.sender.is_some() {
            return;
        }
        self.issue = None;
        self.ready = false;
        self.session += 1;
        let session = self.session;
        let (sender, receiver) = mpsc::channel::<(Display, f32)>();
        self.sender = Some(sender);
        thread::spawn(move || {
            let mut refresh = true;
            loop {
                if refresh {
                    let levels = display::displays()
                        .into_iter()
                        .filter_map(|device| {
                            display::brightness(&device).map(|level| (device, level))
                        })
                        .collect();
                    handle.update_if(move |picker, _| {
                        let panel = &mut picker.displays;
                        panel.session == session && panel.refresh(levels)
                    });
                    refresh = false;
                }

                match receiver.recv_timeout(Duration::from_secs(1)) {
                    Ok((device, level)) => {
                        let result = display::set_brightness(&device, level);
                        handle.update(move |picker, _| {
                            let panel = &mut picker.displays;
                            if panel.session != session {
                                return;
                            }
                            if let Some(entry) = panel.entry(&device.uuid) {
                                entry.in_flight = false;
                            }
                            panel.issue = result.err();
                            panel.send_requested(&device.uuid);
                        });
                    }
                    Err(RecvTimeoutError::Timeout) => refresh = true,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
    }

    pub fn stop(&mut self) {
        self.session += 1;
        let sender = self.sender.take();
        for entry in &mut self.levels {
            if let Some(value) = entry.requested.take()
                && let Some(sender) = &sender
            {
                let _ = sender.send((entry.display.clone(), value));
            }
            entry.previewing = false;
            entry.in_flight = false;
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

    pub fn level(&self, uuid: &str) -> Option<f32> {
        self.levels
            .iter()
            .find(|entry| entry.display.uuid == uuid)
            .map(|entry| entry.level)
    }

    pub fn key_applied(&mut self, uuid: &str, level: f32) -> bool {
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

    pub fn select(&mut self, uuid: &str) {
        self.selected = Some(uuid.to_owned());
    }

    pub fn adjust_selected(&mut self, delta: f32) {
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

    pub fn preview(&mut self, uuid: &str, level: f32) {
        self.select(uuid);
        if let Some(entry) = self.entry(uuid) {
            entry.previewing = true;
        }
        self.set(uuid, level);
    }

    pub fn finish_drag(&mut self, uuid: &str, level: f32, original: f32, cancelled: bool) {
        if let Some(entry) = self.entry(uuid) {
            entry.previewing = false;
        }
        self.set(uuid, if cancelled { original } else { level });
    }

    pub fn set(&mut self, uuid: &str, level: f32) {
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

    fn send_requested(&mut self, uuid: &str) {
        let sender = self.sender.clone();
        let Some(entry) = self.entry(uuid).filter(|entry| !entry.in_flight) else {
            return;
        };
        let Some(level) = entry.requested.take() else {
            return;
        };
        if let Some(sender) = sender {
            if sender.send((entry.display.clone(), level)).is_err() {
                self.issue = Some("Display controls are unavailable".to_owned());
            } else {
                entry.in_flight = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let (sender, receiver) = mpsc::channel();
        panel.sender = Some(sender);

        panel.preview("studio", 0.7);
        let (device, level) = receiver.try_recv().unwrap();
        assert_eq!(level, 0.7);
        assert_eq!(device.uuid, "studio");
        panel.preview("studio", 0.8);
        panel.finish_drag("studio", 0.9, 0.64, false);
        assert!(receiver.try_recv().is_err());
        panel.refresh(vec![(device, 0.7)]);
        assert_eq!(panel.level("studio"), Some(0.9));

        panel.entry("studio").unwrap().in_flight = false;
        panel.send_requested("studio");
        assert_eq!(receiver.try_recv().unwrap().1, 0.9);
        assert!(receiver.try_recv().is_err());
    }
}
