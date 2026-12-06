use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Levels {
    pub volume: Option<f32>,
    pub muted: Option<bool>,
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
        audio.level("ABC", Some(true), |levels| &mut levels.muted);
        audio.level("def", Some(0.7), |levels| &mut levels.volume);

        let mut audio = RememberedAudio::load(path);
        assert_eq!(
            audio.level("AbC", None, |levels| &mut levels.volume),
            Some(0.2)
        );
        assert_eq!(
            audio.level("abc", None, |levels| &mut levels.muted),
            Some(true)
        );
        assert_eq!(
            audio.level("def", None, |levels| &mut levels.volume),
            Some(0.7)
        );
        assert_eq!(audio.level("def", None, |levels| &mut levels.muted), None);
    }
}
