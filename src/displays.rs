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
    pending: usize,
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
                ("studio", "Studio Display", 0.64),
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
                pending: 0,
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
            loop {
                let levels: Vec<_> = display::displays()
                    .into_iter()
                    .filter_map(|device| display::brightness(&device).map(|level| (device, level)))
                    .collect();
                handle.update_if(move |picker, _| {
                    let panel = &mut picker.displays;
                    panel.session == session && panel.refresh(levels)
                });

                match receiver.recv_timeout(Duration::from_secs(1)) {
                    Ok((device, level)) => {
                        let result = display::set_brightness(&device, level);
                        handle.update(move |picker, _| {
                            let panel = &mut picker.displays;
                            if panel.session != session {
                                return;
                            }
                            if let Some(entry) = panel.entry(&device.uuid) {
                                entry.pending = entry.pending.saturating_sub(1);
                            }
                            panel.issue = result.err();
                        });
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
    }

    pub fn stop(&mut self) {
        self.session += 1;
        self.sender = None;
        for entry in &mut self.levels {
            entry.previewing = false;
            entry.pending = 0;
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
                let pending = old.map_or(0, |entry| entry.pending);
                let previewing = old.is_some_and(|entry| entry.previewing);
                let level = old
                    .filter(|_| pending != 0 || previewing)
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
                    pending,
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
            entry.level = level.clamp(0.0, 1.0);
        }
    }

    pub fn finish_drag(&mut self, uuid: &str, level: f32, original: f32, cancelled: bool) {
        if let Some(entry) = self.entry(uuid) {
            entry.previewing = false;
            entry.level = original;
        }
        if !cancelled {
            self.set(uuid, level);
        }
    }

    pub fn set(&mut self, uuid: &str, level: f32) {
        if !level.is_finite() {
            return;
        }
        let level = level.clamp(0.0, 1.0);
        let sender = self.sender.clone();
        let Some(entry) = self.entry(uuid) else {
            return;
        };
        if entry.level == level {
            return;
        }
        if let Some(sender) = sender {
            if sender.send((entry.display.clone(), level)).is_err() {
                self.issue = Some("Display controls are unavailable".to_owned());
                return;
            }
            entry.pending += 1;
        }
        entry.level = level;
    }
}
