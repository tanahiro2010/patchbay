pub mod policy;

use policy::{Action, Step, next_level};
use std::collections::HashMap;

pub const TAP_ERROR: &str = "Couldn't watch the hardware keys";
pub(crate) const INITIAL_VOLUME: f32 = 0.0;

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

pub type Steps = Vec<(bool, Step)>;

#[derive(Default)]
pub struct AudioSteps {
    pub volume: Steps,
    pub toggle_mute: bool,
}

impl AudioSteps {
    pub fn muted_after(&self, muted: bool) -> bool {
        (self.volume.is_empty() && muted) ^ self.toggle_mute
    }
}

#[derive(Default)]
pub struct Batch {
    pub audio: HashMap<u32, AudioSteps>,
    pub brightness: HashMap<u32, Steps>,
}

pub fn fold(actions: impl IntoIterator<Item = Action>) -> Batch {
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

pub fn stepped(level: f32, steps: Steps) -> f32 {
    steps
        .into_iter()
        .fold(level, |level, (up, step)| next_level(level, up, step))
}

pub fn stepped_volume(volume: Option<f32>, steps: Steps) -> f32 {
    stepped(volume.unwrap_or(INITIAL_VOLUME), steps)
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
