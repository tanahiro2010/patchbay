use crate::audio::{Device, Direction};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const DEFAULT_SHORTCUT: &str = "ctrl+alt+shift+space";

static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Priorities {
    pub automatic: bool,
    pub shortcut: String,
    #[serde(default = "default_notify_input")]
    pub notify_input: bool,
    pub notify_output: bool,
    pub notify_camera: bool,
    pub stereo_hfp: bool,
    output: Vec<String>,
    input: Vec<String>,
}

impl Default for Priorities {
    fn default() -> Self {
        Self {
            automatic: false,
            shortcut: DEFAULT_SHORTCUT.to_owned(),
            notify_input: true,
            notify_output: false,
            notify_camera: false,
            stereo_hfp: false,
            output: Vec::new(),
            input: Vec::new(),
        }
    }
}

impl Priorities {
    pub fn load() -> Result<Self, String> {
        let path = priorities_path()?;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => {
                return Err(format!("Could not read audio priorities: {error}"));
            }
        };

        serde_json::from_slice(&bytes)
            .map_err(|error| format!("Could not parse audio priorities: {error}"))
    }

    pub fn save(&self) -> Result<(), String> {
        let path = priorities_path()?;
        let directory = path
            .parent()
            .ok_or_else(|| "Audio priorities path has no parent directory".to_owned())?;
        fs::create_dir_all(directory)
            .map_err(|error| format!("Could not create audio priorities directory: {error}"))?;

        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| format!("Could not serialise audio priorities: {error}"))?;
        let (mut temporary_file, temporary_path) = create_temporary_file(&path)?;

        let result = (|| {
            temporary_file
                .write_all(&bytes)
                .map_err(|error| format!("Could not write audio priorities: {error}"))?;
            temporary_file
                .sync_all()
                .map_err(|error| format!("Could not sync audio priorities: {error}"))?;
            drop(temporary_file);
            fs::rename(&temporary_path, &path)
                .map_err(|error| format!("Could not replace audio priorities: {error}"))
        })();

        if result.is_err() {
            let _ = fs::remove_file(temporary_path);
        }

        result
    }

    pub fn sort(&self, devices: &mut [Device]) {
        let output_ranks = ranks(&self.output);
        let input_ranks = ranks(&self.input);

        devices.sort_by_cached_key(|device| {
            let rank = match device.direction {
                Direction::Output => output_ranks.get(device.uid.as_str()).copied(),
                Direction::Input => input_ranks.get(device.uid.as_str()).copied(),
            };

            (
                direction_rank(device.direction),
                rank.is_none(),
                rank.unwrap_or_default(),
                device.name.to_lowercase(),
                device.name.clone(),
                device.uid.clone(),
                device.id,
                device.active,
            )
        });
    }

    pub fn exchange(&mut self, devices: &[Device], left: &Device, right: &Device) {
        if left.direction != right.direction || left.uid == right.uid {
            return;
        }

        let direction = left.direction;
        let connected_order = unique_uids(
            devices
                .iter()
                .filter(|device| device.direction == direction)
                .map(|device| device.uid.as_str()),
        );
        let priorities = self.order_mut(direction);
        remember_connected_order(priorities, connected_order);

        let Some(left_index) = priorities.iter().position(|uid| uid == &left.uid) else {
            return;
        };
        let Some(right_index) = priorities.iter().position(|uid| uid == &right.uid) else {
            return;
        };
        priorities.swap(left_index, right_index);
    }

    pub fn preferred<'a>(&self, devices: &'a [Device], direction: Direction) -> Option<&'a Device> {
        self.order(direction).iter().find_map(|uid| {
            devices
                .iter()
                .find(|device| device.direction == direction && device.uid == *uid)
        })
    }

    fn order(&self, direction: Direction) -> &[String] {
        match direction {
            Direction::Output => &self.output,
            Direction::Input => &self.input,
        }
    }

    fn order_mut(&mut self, direction: Direction) -> &mut Vec<String> {
        match direction {
            Direction::Output => &mut self.output,
            Direction::Input => &mut self.input,
        }
    }
}

fn priorities_path() -> Result<PathBuf, String> {
    let home = env::var_os("HOME")
        .ok_or_else(|| "Could not locate the home directory for audio priorities".to_owned())?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("Audio Switcher")
        .join("priorities.json"))
}

fn default_notify_input() -> bool {
    true
}

fn create_temporary_file(path: &Path) -> Result<(File, PathBuf), String> {
    let directory = path
        .parent()
        .ok_or_else(|| "Audio priorities path has no parent directory".to_owned())?;

    for _ in 0..100 {
        let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temporary_path =
            directory.join(format!(".priorities-{}-{sequence}.tmp", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary_path)
        {
            Ok(file) => return Ok((file, temporary_path)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "Could not create temporary audio priorities file: {error}"
                ));
            }
        }
    }

    Err("Could not allocate a temporary audio priorities file".to_owned())
}

fn ranks(order: &[String]) -> HashMap<&str, usize> {
    let mut ranks = HashMap::new();
    for (index, uid) in order.iter().enumerate() {
        ranks.entry(uid.as_str()).or_insert(index);
    }
    ranks
}

fn direction_rank(direction: Direction) -> u8 {
    match direction {
        Direction::Output => 0,
        Direction::Input => 1,
    }
}

fn unique_uids<'a>(uids: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    uids.filter(|uid| seen.insert(*uid))
        .map(str::to_owned)
        .collect()
}

fn remember_connected_order(priorities: &mut Vec<String>, connected_order: Vec<String>) {
    if connected_order.is_empty() {
        return;
    }

    let connected: HashSet<String> = connected_order.iter().cloned().collect();
    let mut remaining_connected = connected_order.into_iter();
    let mut seen = HashSet::new();
    let mut updated = Vec::with_capacity(priorities.len().max(connected.len()));

    for uid in priorities.drain(..) {
        if !seen.insert(uid.clone()) {
            continue;
        }

        if connected.contains(&uid) {
            if let Some(next_uid) = remaining_connected.next() {
                updated.push(next_uid);
            }
        } else {
            updated.push(uid);
        }
    }

    updated.extend(remaining_connected);
    *priorities = updated;
}

#[cfg(test)]
mod tests {
    use super::Priorities;
    use crate::audio::{Device, Direction};

    fn device(uid: &str, name: &str, direction: Direction, id: u32) -> Device {
        Device {
            id,
            uid: uid.to_owned(),
            name: name.to_owned(),
            direction,
            active: false,
        }
    }

    #[test]
    fn sort_uses_direction_priority_then_case_insensitive_name_and_ties() {
        let priorities = Priorities {
            output: vec!["output-second".to_owned(), "output-first".to_owned()],
            input: vec!["input-first".to_owned()],
            ..Priorities::default()
        };
        let mut devices = vec![
            device("input-z", "same", Direction::Input, 8),
            device("output-unranked", "Beta", Direction::Output, 4),
            device("output-first", "Zeta", Direction::Output, 3),
            device("input-first", "Zulu", Direction::Input, 7),
            device("output-second", "Alpha", Direction::Output, 2),
            device("input-a", "Same", Direction::Input, 6),
        ];

        priorities.sort(&mut devices);

        let ordered: Vec<_> = devices.iter().map(|device| device.uid.as_str()).collect();
        assert_eq!(
            ordered,
            [
                "output-second",
                "output-first",
                "output-unranked",
                "input-first",
                "input-a",
                "input-z",
            ]
        );
    }

    #[test]
    fn exchange_updates_connected_order_and_keeps_disconnected_slots() {
        let mut priorities = Priorities {
            output: vec![
                "speaker-a".to_owned(),
                "disconnected-a".to_owned(),
                "speaker-b".to_owned(),
                "disconnected-b".to_owned(),
            ],
            ..Priorities::default()
        };
        let devices = vec![
            device("speaker-b", "B", Direction::Output, 2),
            device("speaker-new", "New", Direction::Output, 3),
            device("speaker-a", "A", Direction::Output, 1),
            device("microphone", "Mic", Direction::Input, 4),
        ];
        let left = devices[0].clone();
        let right = devices[2].clone();

        priorities.exchange(&devices, &left, &right);

        assert_eq!(
            priorities.output,
            vec![
                "speaker-a".to_owned(),
                "disconnected-a".to_owned(),
                "speaker-new".to_owned(),
                "disconnected-b".to_owned(),
                "speaker-b".to_owned(),
            ]
        );
    }

    #[test]
    fn preferred_skips_disconnected_preferences_and_requires_a_saved_order() {
        let priorities = Priorities {
            output: vec!["disconnected".to_owned(), "speaker".to_owned()],
            ..Priorities::default()
        };
        let devices = [device("speaker", "Speakers", Direction::Output, 1)];

        assert_eq!(
            priorities
                .preferred(&devices, Direction::Output)
                .map(|device| device.uid.as_str()),
            Some("speaker")
        );
        assert!(priorities.preferred(&devices, Direction::Input).is_none());
    }

    #[test]
    fn notification_flags_have_defaults_for_old_and_new_settings() {
        let defaults = Priorities::default();
        assert!(defaults.notify_input);
        assert!(!defaults.notify_output);

        let old_settings: Priorities = serde_json::from_str(r#"{"automatic":true}"#).unwrap();
        assert!(old_settings.automatic);
        assert!(old_settings.notify_input);
        assert!(!old_settings.notify_output);
    }
}
