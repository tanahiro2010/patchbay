use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::Control;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Levels {
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    #[serde(default)]
    mute_readable: bool,
}

#[derive(Default)]
pub(super) struct RememberedAudio {
    path: Option<PathBuf>,
    displays: HashMap<String, Levels>,
}

impl RememberedAudio {
    pub fn load(path: PathBuf) -> Self {
        let mut displays: HashMap<String, Levels> = fs::read(&path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        for levels in displays.values_mut() {
            levels.volume = levels.volume.filter(|level| (0.0..=1.0).contains(level));
            if !levels.mute_readable {
                levels.muted = None;
            }
        }
        Self {
            path: Some(path),
            displays,
        }
    }

    pub fn level<T: Copy + PartialEq>(
        &mut self,
        uuid: &str,
        current: Option<T>,
        field: impl FnOnce(&mut Levels) -> &mut Option<T>,
    ) -> Option<T> {
        let saved = field(self.displays.entry(uuid.to_ascii_uppercase()).or_default());
        if current.is_some() && current != *saved {
            *saved = current;
            if let Err(error) = self.save() {
                eprintln!("Could not save display audio levels: {error}");
            }
            return current;
        }
        *saved
    }

    pub fn mute(&self, uuid: &str) -> Control<bool> {
        match self.displays.get(&uuid.to_ascii_uppercase()) {
            Some(levels) if levels.mute_readable => Control::available(levels.muted),
            _ => Control::Unavailable,
        }
    }

    pub fn record_mute_reading(&mut self, uuid: &str, muted: bool) {
        self.level(uuid, Some(muted), |levels| {
            levels.mute_readable = true;
            &mut levels.muted
        });
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec(&self.displays)?)?;
        fs::rename(temporary, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_levels_survive_relaunch_by_display_and_control() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ddc-audio.json");
        let mut audio = RememberedAudio::load(path.clone());
        audio.level("abc", Some(0.2), |levels| &mut levels.volume);
        audio.record_mute_reading("ABC", true);
        audio.level("def", Some(0.7), |levels| &mut levels.volume);

        let mut audio = RememberedAudio::load(path);
        assert_eq!(
            audio.level("AbC", None, |levels| &mut levels.volume),
            Some(0.2)
        );
        assert_eq!(audio.mute("abc"), Control::Known(true));
        assert_eq!(
            audio.level("def", None, |levels| &mut levels.volume),
            Some(0.7)
        );
        assert_eq!(audio.mute("def"), Control::Unavailable);
    }

    #[test]
    fn mute_requires_confirmed_support_even_with_a_remembered_value() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ddc-audio.json");
        fs::write(
            &path,
            r#"{"ABC":{"volume":0.2,"muted":true},"DEF":{"mute_readable":true}}"#,
        )
        .unwrap();
        let mut audio = RememberedAudio::load(path.clone());
        assert_eq!(audio.mute("abc"), Control::Unavailable);
        assert_eq!(audio.mute("def"), Control::Unknown);
        assert_eq!(
            audio.level("abc", None, |levels| &mut levels.volume),
            Some(0.2)
        );
        audio.record_mute_reading("abc", true);
        assert_eq!(
            RememberedAudio::load(path).mute("abc"),
            Control::Known(true)
        );
    }
}
