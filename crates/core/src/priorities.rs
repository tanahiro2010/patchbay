use patchbay_types::{BluetoothDevice, Device, Direction};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub enum PriorityFile {
    InMemory,
    Ready(PathBuf),
    Unavailable(String),
    LoadFailed { path: PathBuf, error: String },
    Recovered(PathBuf),
}

impl PriorityFile {
    pub fn load(path: Result<PathBuf, String>) -> (Self, Priorities) {
        let path = match path {
            Ok(path) => path,
            Err(error) => return (Self::Unavailable(error), Priorities::default()),
        };
        match Priorities::load(&path) {
            Ok(priorities) => (Self::Ready(path), priorities),
            Err(error) => (Self::LoadFailed { path, error }, Priorities::default()),
        }
    }

    pub(crate) fn load_error(&self) -> Option<&str> {
        match self {
            Self::LoadFailed { error, .. } | Self::Unavailable(error) => Some(error),
            _ => None,
        }
    }

    pub(crate) fn allows_automatic_save(&self) -> bool {
        matches!(self, Self::Ready(_) | Self::InMemory)
    }

    pub fn save(&mut self, priorities: &Priorities) -> Result<(), String> {
        match self {
            Self::InMemory => Ok(()),
            Self::Unavailable(error) => Err(error.clone()),
            Self::Ready(path) | Self::Recovered(path) => priorities.save(path, false),
            Self::LoadFailed { path, .. } => {
                priorities.save(path, true)?;
                *self = Self::Recovered(path.clone());
                Ok(())
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MenuBarIcon {
    #[default]
    Output,
    Fixed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(from = "i32")]
pub struct PanelOpacity(i32);

impl PanelOpacity {
    pub const MIN: Self = Self(-32);
    pub const MAX: Self = Self(31);

    fn baseline(dark: bool) -> i32 {
        if dark { 66 } else { 62 }
    }

    pub fn from_percent(percent: i32, dark: bool) -> Self {
        Self::from(percent.saturating_sub(Self::baseline(dark)))
    }

    pub fn percent(self, dark: bool) -> i32 {
        Self::baseline(dark) + self.0
    }
}

impl From<i32> for PanelOpacity {
    fn from(offset: i32) -> Self {
        Self(offset.clamp(Self::MIN.0, Self::MAX.0))
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Priorities {
    pub auto_update: bool,
    pub automatic: bool,
    pub compact_rows: bool,
    pub menu_bar_icon: MenuBarIcon,
    pub(crate) panel_opacity_offset: PanelOpacity,
    #[serde(alias = "dim_closed_lid_mic")]
    pub skip_closed_lid_mic: bool,
    #[serde(default = "default_notify_input")]
    pub notify_input: bool,
    pub notify_output: bool,
    pub stereo_hfp: bool,
    pub bluetooth_disconnection: bool,
    pub hardware_keys: bool,
    pub audio_open: bool,
    pub displays_open: bool,
    output: Vec<String>,
    input: Vec<String>,
    hidden_input: BTreeSet<String>,
    hidden_output: BTreeSet<String>,
    bluetooth_input: BTreeMap<String, String>,
    bluetooth_output: BTreeMap<String, String>,
}

impl Default for Priorities {
    fn default() -> Self {
        Self {
            auto_update: true,
            automatic: false,
            compact_rows: false,
            menu_bar_icon: MenuBarIcon::default(),
            panel_opacity_offset: PanelOpacity::default(),
            skip_closed_lid_mic: false,
            notify_input: true,
            notify_output: false,
            stereo_hfp: false,
            bluetooth_disconnection: false,
            hardware_keys: false,
            audio_open: true,
            displays_open: false,
            output: Vec::new(),
            input: Vec::new(),
            hidden_input: BTreeSet::new(),
            hidden_output: BTreeSet::new(),
            bluetooth_input: BTreeMap::new(),
            bluetooth_output: BTreeMap::new(),
        }
    }
}

impl Priorities {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => {
                return Err(format!("Could not read audio priorities: {error}"));
            }
        };

        serde_json::from_slice(&bytes).map_err(|error| format!("Could not parse audio priorities: {error}"))
    }

    fn save(&self, path: &Path, preserve_original: bool) -> Result<(), String> {
        let directory = path
            .parent()
            .ok_or_else(|| "Audio priorities path has no parent directory".to_owned())?;
        fs::create_dir_all(directory)
            .map_err(|error| format!("Could not create audio priorities directory: {error}"))?;

        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| format!("Could not serialise audio priorities: {error}"))?;
        let (mut temporary_file, temporary_path) = create_temporary_file(path)?;

        let result = (|| {
            temporary_file
                .write_all(&bytes)
                .map_err(|error| format!("Could not write audio priorities: {error}"))?;
            temporary_file
                .sync_all()
                .map_err(|error| format!("Could not sync audio priorities: {error}"))?;
            drop(temporary_file);
            if preserve_original {
                preserve_unreadable_file(path)?;
            }
            fs::rename(&temporary_path, path)
                .map_err(|error| format!("Could not replace audio priorities: {error}"))
        })();

        if result.is_err() {
            let _ = fs::remove_file(temporary_path);
        }

        result
    }

    pub(crate) fn sort(&self, devices: &mut [Device]) {
        let output_ranks = ranks(&self.output);
        let input_ranks = ranks(&self.input);

        devices.sort_by_cached_key(|device| {
            let uid = priority_uid(&device.uid);
            let rank = match device.direction {
                Direction::Output => output_ranks.get(&uid).copied(),
                Direction::Input => input_ranks.get(&uid).copied(),
            };

            (
                direction_rank(device.direction),
                rank.is_none(),
                rank.unwrap_or_default(),
                device.name.to_lowercase(),
                device.name.clone(),
                device.uid.clone(),
                device.id,
            )
        });
    }

    pub(crate) fn is_hidden(&self, device: &Device) -> bool {
        let uid = priority_uid(&device.uid);
        match device.direction {
            Direction::Input => &self.hidden_input,
            Direction::Output => &self.hidden_output,
        }
        .iter()
        .any(|hidden| priority_uid(hidden) == uid)
    }

    pub(crate) fn remember_bluetooth(&mut self, devices: &[Device]) -> bool {
        let mut changed = false;
        for device in devices
            .iter()
            .filter(|device| device.bluetooth && device.available)
        {
            let known = match device.direction {
                Direction::Input => &mut self.bluetooth_input,
                Direction::Output => &mut self.bluetooth_output,
            };
            let uid = priority_uid(&device.uid);
            if known.get(&uid) != Some(&device.name) {
                known.insert(uid, device.name.clone());
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn disconnected_bluetooth(
        &self,
        devices: &[Device],
        paired: &[BluetoothDevice],
    ) -> Vec<Device> {
        let mut offline = Vec::new();
        let mut seen = devices
            .iter()
            .map(|device| (device.direction, priority_uid(&device.uid)))
            .collect::<HashSet<_>>();
        let coreaudio_uids = devices
            .iter()
            .map(|device| priority_uid(&device.uid))
            .collect::<HashSet<_>>();
        for paired in paired {
            let uid = format!("Bluetooth:{}", paired.address);
            if paired.connected && coreaudio_uids.contains(&uid) {
                continue;
            }
            for (direction, supported, known) in [
                (Direction::Input, paired.has_input, &self.bluetooth_input),
                (Direction::Output, paired.has_output, &self.bluetooth_output),
            ] {
                let remembered = known.iter().find(|(key, _)| priority_uid(key) == uid);
                if (supported || remembered.is_some()) && seen.insert((direction, uid.clone())) {
                    let name = remembered
                        .filter(|_| paired.name == paired.address)
                        .map_or(&paired.name, |(_, name)| name);
                    offline.push(disconnected_device(uid.clone(), name.clone(), direction));
                }
            }
        }
        offline
    }

    pub(crate) fn set_hidden(&mut self, device: &Device, hide: bool) {
        if self.is_hidden(device) != hide {
            self.toggle_hidden(device);
        }
    }

    pub(crate) fn toggle_hidden(&mut self, device: &Device) {
        let hidden = match device.direction {
            Direction::Input => &mut self.hidden_input,
            Direction::Output => &mut self.hidden_output,
        };
        let uid = priority_uid(&device.uid);
        let original = hidden.len();
        hidden.retain(|candidate| priority_uid(candidate) != uid);
        if hidden.len() == original {
            hidden.insert(uid);
        }
    }

    pub(crate) fn move_group<'a>(
        &mut self,
        devices: &[Device],
        direction: Direction,
        affected: impl Iterator<Item = &'a Device>,
        towards_end: bool,
    ) {
        let mut affected_order = unique_uids(affected.map(|device| device.uid.as_str()));
        if affected_order.len() < 2 {
            return;
        }
        let connected_order = unique_uids(
            devices
                .iter()
                .filter(|device| device.direction == direction)
                .map(|device| device.uid.as_str()),
        );
        let priorities = self.order_mut(direction);
        remember_connected_order(priorities, connected_order);

        if towards_end {
            affected_order.rotate_left(1);
        } else {
            affected_order.rotate_right(1);
        }
        remember_connected_order(priorities, affected_order);
    }

    fn order_mut(&mut self, direction: Direction) -> &mut Vec<String> {
        match direction {
            Direction::Output => &mut self.output,
            Direction::Input => &mut self.input,
        }
    }
}

fn default_notify_input() -> bool {
    true
}

fn preserve_unreadable_file(path: &Path) -> Result<(), String> {
    for number in 1..=u64::MAX {
        let backup = path.with_added_extension(format!("bad-{number}"));
        match fs::hard_link(path, backup) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!("Could not preserve unreadable audio priorities: {error}"));
            }
        }
    }
    Err("Could not allocate a backup for unreadable audio priorities".into())
}

fn create_temporary_file(path: &Path) -> Result<(File, PathBuf), String> {
    let directory = path
        .parent()
        .ok_or_else(|| "Audio priorities path has no parent directory".to_owned())?;

    for _ in 0..100 {
        let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temporary_path = directory.join(format!(".priorities-{}-{sequence}.tmp", std::process::id()));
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

pub(crate) fn priority_uid(uid: &str) -> String {
    patchbay_types::address_from_audio_uid(uid)
        .map_or_else(|| uid.to_owned(), |address| format!("Bluetooth:{address}"))
}

fn disconnected_device(uid: String, name: String, direction: Direction) -> Device {
    Device {
        id: 0,
        uid,
        name,
        direction,
        active: false,
        available: false,
        can_be_default: false,
        bluetooth: true,
        built_in: false,
        supports_stereo_hfp: false,
    }
}

fn ranks(order: &[String]) -> HashMap<String, usize> {
    let mut ranks = HashMap::new();
    for (index, uid) in order.iter().enumerate() {
        ranks.entry(priority_uid(uid)).or_insert(index);
    }
    ranks
}

fn direction_rank(direction: Direction) -> u8 {
    match direction {
        Direction::Input => 0,
        Direction::Output => 1,
    }
}

fn unique_uids<'a>(uids: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    uids.map(priority_uid)
        .filter(|uid| seen.insert(uid.clone()))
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

    for uid in priorities.drain(..).map(|uid| priority_uid(&uid)) {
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
    use super::{MenuBarIcon, PanelOpacity, Priorities};
    use patchbay_types::{BluetoothDevice, Device, Direction};

    #[test]
    fn legacy_device_text_preference_is_ignored_and_dropped_on_save() {
        let priorities: Priorities =
            serde_json::from_str(r#"{"larger_text":true,"compact_rows":true}"#).unwrap();
        assert!(priorities.compact_rows);
        let saved = serde_json::to_value(priorities).unwrap();
        assert!(saved.get("larger_text").is_none());
    }

    #[test]
    fn panel_opacity_preserves_both_appearance_defaults() {
        let legacy: Priorities = serde_json::from_str(r#"{"compact_rows":true}"#).unwrap();
        for priorities in [Priorities::default(), legacy] {
            assert_eq!(priorities.panel_opacity_offset.percent(true), 66);
            assert_eq!(priorities.panel_opacity_offset.percent(false), 62);
        }
    }

    #[test]
    fn panel_opacity_clamps_input_and_saved_offsets() {
        for (value, expected) in [(i32::MIN, PanelOpacity::MIN), (i32::MAX, PanelOpacity::MAX)] {
            let saved = serde_json::json!({ "panel_opacity_offset": value });
            let restored: Priorities = serde_json::from_value(saved).unwrap();
            assert_eq!(restored.panel_opacity_offset, expected);
            for dark in [true, false] {
                assert_eq!(PanelOpacity::from_percent(value, dark), expected);
            }
        }
    }

    #[test]
    fn old_settings_expand_only_audio() {
        let priorities: Priorities = serde_json::from_str(r#"{"compact_rows":true}"#).unwrap();
        assert!(priorities.audio_open);
        assert!(!priorities.displays_open);
    }

    #[test]
    fn section_preferences_round_trip_independently() {
        for audio_open in [false, true] {
            for displays_open in [false, true] {
                let priorities = Priorities {
                    audio_open,
                    displays_open,
                    ..Priorities::default()
                };
                let saved = serde_json::to_vec(&priorities).unwrap();
                let restored: Priorities = serde_json::from_slice(&saved).unwrap();
                assert_eq!(restored.audio_open, audio_open);
                assert_eq!(restored.displays_open, displays_open);
            }
        }
    }

    #[test]
    fn old_priorities_default_menu_bar_icon_to_output() {
        let priorities: Priorities = serde_json::from_str(r#"{"automatic":true}"#).unwrap();
        assert_eq!(priorities.menu_bar_icon, MenuBarIcon::Output);
    }

    #[test]
    fn menu_bar_icon_round_trips() {
        for (mode, label) in [(MenuBarIcon::Fixed, "fixed"), (MenuBarIcon::Output, "output")] {
            let priorities = Priorities {
                menu_bar_icon: mode,
                ..Priorities::default()
            };
            let json = serde_json::to_value(priorities).unwrap();
            assert_eq!(json["menu_bar_icon"], label);
            assert_eq!(
                serde_json::from_value::<Priorities>(json).unwrap().menu_bar_icon,
                mode
            );
        }
    }

    #[test]
    fn old_priorities_leave_hardware_keys_off() {
        let priorities: Priorities = serde_json::from_str(r#"{"automatic":true}"#).unwrap();
        assert!(!priorities.hardware_keys);
    }

    #[test]
    fn hardware_key_preference_round_trips() {
        let priorities = Priorities {
            hardware_keys: true,
            ..Priorities::default()
        };
        let saved = serde_json::to_vec(&priorities).unwrap();
        let restored: Priorities = serde_json::from_slice(&saved).unwrap();
        assert!(restored.hardware_keys);
    }

    fn device(uid: &str, name: &str, direction: Direction, id: u32) -> Device {
        Device {
            id,
            uid: uid.to_owned(),
            name: name.to_owned(),
            direction,
            active: false,
            available: true,
            can_be_default: true,
            bluetooth: false,
            built_in: false,
            supports_stereo_hfp: false,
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
                "input-first",
                "input-a",
                "input-z",
                "output-second",
                "output-first",
                "output-unranked",
            ]
        );
    }

    #[test]
    fn moving_devices_keeps_disconnected_slots() {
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
        priorities.move_group(&devices, Direction::Output, devices[..3].iter(), true);

        assert_eq!(
            priorities.output,
            vec![
                "speaker-new".to_owned(),
                "disconnected-a".to_owned(),
                "speaker-a".to_owned(),
                "disconnected-b".to_owned(),
                "speaker-b".to_owned(),
            ]
        );
    }

    #[test]
    fn hidden_devices_persist_by_direction() {
        let mut priorities = Priorities::default();
        let input = device("interface", "USB Interface", Direction::Input, 1);
        let output = device("interface", "USB Interface", Direction::Output, 1);
        priorities.toggle_hidden(&input);

        let saved = serde_json::to_vec(&priorities).unwrap();
        let restored: Priorities = serde_json::from_slice(&saved).unwrap();
        assert!(restored.is_hidden(&input));
        assert!(!restored.is_hidden(&output));

        priorities.toggle_hidden(&input);
        assert!(!priorities.is_hidden(&input));
    }

    #[test]
    fn connected_headset_with_only_an_output_has_no_reconnectable_input() {
        let input = device("08:00:27:10:20:30:input", "Sony", Direction::Input, 1);
        let mut priorities = Priorities::default();
        priorities.remember_bluetooth(&[Device {
            bluetooth: true,
            ..input
        }]);
        let paired = BluetoothDevice {
            address: "08-00-27-10-20-30".into(),
            name: "Sony".into(),
            connected: true,
            has_input: true,
            has_output: true,
        };
        let output = device("08:00:27:10:20:30:output", "Sony", Direction::Output, 2);
        assert!(priorities.disconnected_bluetooth(&[output], &[paired]).is_empty());
    }

    #[test]
    fn bluetooth_link_without_coreaudio_device_is_listed_as_disconnected() {
        let priorities = Priorities::default();
        let paired = [BluetoothDevice {
            address: "AA-BB-CC-DD-EE-FF".into(),
            name: "AirPods Pro 3".into(),
            connected: true,
            has_input: true,
            has_output: true,
        }];
        let offline = priorities.disconnected_bluetooth(&[], &paired);
        let rows: Vec<_> = offline
            .iter()
            .map(|device| {
                (
                    device.uid.as_str(),
                    device.name.as_str(),
                    device.direction,
                    device.available,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "Bluetooth:AA-BB-CC-DD-EE-FF",
                    "AirPods Pro 3",
                    Direction::Input,
                    false
                ),
                (
                    "Bluetooth:AA-BB-CC-DD-EE-FF",
                    "AirPods Pro 3",
                    Direction::Output,
                    false
                ),
            ]
        );

        let present = [
            device("aa:bb:cc:dd:ee:ff:input", "AirPods Pro 3", Direction::Input, 1),
            device("aa:bb:cc:dd:ee:ff:output", "AirPods Pro 3", Direction::Output, 2),
        ];
        assert!(priorities.disconnected_bluetooth(&present, &paired).is_empty());
    }

    #[test]
    fn paired_placeholders_preserve_priority_and_known_directions() {
        let address = "08-00-27-10-20-30";
        let sony_uid = "08:00:27:10:20:30:output";
        let mut priorities = Priorities {
            output: vec!["speakers".to_owned(), sony_uid.to_owned(), "dock".to_owned()],
            ..Priorities::default()
        };
        let mut sony_input = device("08:00:27:10:20:30:input", "Sony", Direction::Input, 1);
        sony_input.bluetooth = true;
        priorities.remember_bluetooth(&[sony_input.clone()]);
        let paired = [
            BluetoothDevice {
                address: address.to_owned(),
                connected: false,
                name: "Sony".to_owned(),
                has_input: false,
                has_output: true,
            },
            BluetoothDevice {
                address: "08-00-27-10-20-31".to_owned(),
                connected: false,
                name: "Headphones".to_owned(),
                has_input: false,
                has_output: true,
            },
        ];
        let mut devices = vec![
            device("dock", "Dock", Direction::Output, 2),
            device("speakers", "Speakers", Direction::Output, 3),
        ];
        devices.extend(priorities.disconnected_bluetooth(&devices, &paired));
        priorities.sort(&mut devices);
        let rows: Vec<_> = devices
            .iter()
            .map(|device| (device.name.as_str(), device.direction, device.available))
            .collect();
        assert_eq!(
            rows,
            [
                ("Sony", Direction::Input, false),
                ("Speakers", Direction::Output, true),
                ("Sony", Direction::Output, false),
                ("Dock", Direction::Output, true),
                ("Headphones", Direction::Output, false),
            ]
        );
        assert!(
            priorities
                .disconnected_bluetooth(&[sony_input], &paired)
                .iter()
                .all(|device| device.direction == Direction::Output)
        );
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
