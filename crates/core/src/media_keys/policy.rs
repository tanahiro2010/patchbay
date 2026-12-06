use device_switcher_types::Control;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MediaKey {
    VolumeUp,
    VolumeDown,
    Mute,
    BrightnessUp,
    BrightnessDown,
}

impl MediaKey {
    pub fn is_brightness(self) -> bool {
        matches!(self, Self::BrightnessUp | Self::BrightnessDown)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Down,
    Repeat,
    Up,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Coarse,
    Fine,
}

pub fn decode(subtype: i16, data1: isize) -> Option<(MediaKey, Phase)> {
    if subtype != 8 {
        return None;
    }
    let key = match (data1 >> 16) & 0xffff {
        0 => MediaKey::VolumeUp,
        1 => MediaKey::VolumeDown,
        2 => MediaKey::BrightnessUp,
        3 => MediaKey::BrightnessDown,
        7 => MediaKey::Mute,
        _ => return None,
    };
    let phase = match (data1 >> 8) & 0xff {
        0xA if data1 & 1 != 0 => Phase::Repeat,
        0xA => Phase::Down,
        0xB => Phase::Up,
        _ => return None,
    };
    Some((key, phase))
}

pub fn modifiers(flags: u64) -> Option<Step> {
    const SHIFT: u64 = 0x2_0000;
    const CONTROL: u64 = 0x4_0000;
    const OPTION: u64 = 0x8_0000;
    const COMMAND: u64 = 0x10_0000;

    if flags & (COMMAND | CONTROL) != 0 {
        return None;
    }
    match flags & (OPTION | SHIFT) {
        OPTION => None,
        flags if flags == OPTION | SHIFT => Some(Step::Fine),
        _ => Some(Step::Coarse),
    }
}

#[derive(Clone, Default)]
pub struct Gate {
    pub volume: Option<u32>,
    pub mute: bool,
    pub displays: Vec<u32>,
    pub main_display: u32,
}

impl Gate {
    pub fn audio(device: u32, volume: Control<f32>, muted: Control<bool>) -> Self {
        let volume = volume.is_available().then_some(device);
        Self {
            volume,
            mute: volume.is_some() && muted.is_available(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Volume { device: u32, up: bool, step: Step },
    ToggleMute { device: u32 },
    Brightness { display: u32, up: bool, step: Step },
}

#[derive(Debug, Eq, PartialEq)]
pub enum Verdict {
    Pass,
    Swallow,
    Act(Action),
}

#[derive(Default)]
pub struct Latch([Option<Action>; 5]);

impl Latch {
    pub fn pass(&mut self, key: MediaKey) {
        self.0[key as usize] = None;
    }
}

pub fn decide(
    key: MediaKey,
    phase: Phase,
    step: Option<Step>,
    cursor_display: Option<u32>,
    gate: Option<&Gate>,
    reconfiguring: bool,
    latch: &mut Latch,
) -> Verdict {
    let held = &mut latch.0[key as usize];
    match phase {
        Phase::Up => {
            return if held.take().is_some() {
                Verdict::Swallow
            } else {
                Verdict::Pass
            };
        }
        Phase::Repeat => {
            return match *held {
                Some(Action::ToggleMute { .. }) => Verdict::Swallow,
                Some(action) => Verdict::Act(action),
                None => Verdict::Pass,
            };
        }
        Phase::Down => {}
    }
    *held = gate.zip(step).and_then(|(gate, step)| match key {
        MediaKey::VolumeUp | MediaKey::VolumeDown => gate.volume.map(|device| Action::Volume {
            device,
            up: key == MediaKey::VolumeUp,
            step,
        }),
        MediaKey::Mute => gate
            .volume
            .filter(|_| gate.mute)
            .map(|device| Action::ToggleMute { device }),
        MediaKey::BrightnessUp | MediaKey::BrightnessDown => {
            let display = cursor_display.unwrap_or(gate.main_display);
            (!reconfiguring && gate.displays.contains(&display)).then_some(Action::Brightness {
                display,
                up: key == MediaKey::BrightnessUp,
                step,
            })
        }
    });
    held.map_or(Verdict::Pass, Verdict::Act)
}

pub(crate) fn next_level(level: f32, up: bool, step: Step) -> f32 {
    let next = match (step, up) {
        (Step::Coarse, true) => ((level * 16.0 + 0.25).floor() + 1.0) / 16.0,
        (Step::Coarse, false) => ((level * 16.0 - 0.25).ceil() - 1.0) / 16.0,
        (Step::Fine, true) => level + 1.0 / 64.0,
        (Step::Fine, false) => level - 1.0 / 64.0,
    };
    next.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_only_supported_system_defined_key_phases() {
        for (code, key) in [
            (0, MediaKey::VolumeUp),
            (1, MediaKey::VolumeDown),
            (2, MediaKey::BrightnessUp),
            (3, MediaKey::BrightnessDown),
            (7, MediaKey::Mute),
        ] {
            for (state, phase) in [
                (0xA00, Phase::Down),
                (0xA01, Phase::Repeat),
                (0xB00, Phase::Up),
            ] {
                assert_eq!(decode(8, code << 16 | state), Some((key, phase)));
            }
        }
        for code in 16..=22 {
            assert_eq!(decode(8, code << 16 | 0xA00), None);
        }
        assert_eq!(decode(7, 0xA00), None);
        assert_eq!(decode(8, 0xC00), None);
    }

    #[test]
    fn handles_only_the_supported_modifier_combinations() {
        for flags in [0x4_0000, 0x8_0000, 0x10_0000, 0x1A_0000] {
            assert_eq!(modifiers(flags), None);
        }
        for flags in [0, 0x2_0000, 0x20_0000, 0x80_0000] {
            assert_eq!(modifiers(flags), Some(Step::Coarse));
        }
        assert_eq!(modifiers(0xA_0000), Some(Step::Fine));
    }

    #[test]
    fn volume_and_mute_require_separate_eligibility() {
        let mut gate = Gate::default();
        let mut latch = Latch::default();
        let mut down = |key, gate: Option<&Gate>| {
            decide(
                key,
                Phase::Down,
                Some(Step::Coarse),
                None,
                gate,
                false,
                &mut latch,
            )
        };
        assert_eq!(down(MediaKey::VolumeUp, None), Verdict::Pass);
        assert_eq!(down(MediaKey::VolumeUp, Some(&gate)), Verdict::Pass);
        let gate = &mut gate;
        gate.volume = Some(42);
        assert_eq!(down(MediaKey::Mute, Some(gate)), Verdict::Pass);
        assert_eq!(
            down(MediaKey::VolumeUp, Some(gate)),
            Verdict::Act(Action::Volume {
                device: 42,
                up: true,
                step: Step::Coarse
            })
        );
        gate.mute = true;
        assert_eq!(
            down(MediaKey::Mute, Some(gate)),
            Verdict::Act(Action::ToggleMute { device: 42 })
        );
    }

    #[test]
    fn mute_passes_without_a_volume_target_even_when_mute_is_available() {
        let gate = Gate {
            volume: None,
            mute: true,
            ..Gate::default()
        };
        assert_eq!(
            decide(
                MediaKey::Mute,
                Phase::Down,
                Some(Step::Coarse),
                None,
                Some(&gate),
                false,
                &mut Latch::default(),
            ),
            Verdict::Pass
        );
    }

    #[test]
    fn unknown_ddc_volume_arms_volume_and_mute() {
        for mute in [Control::Known(true), Control::Unknown] {
            let gate = Gate::audio(42, Control::Unknown, mute);
            for (key, expected) in [
                (
                    MediaKey::VolumeUp,
                    Action::Volume {
                        device: 42,
                        up: true,
                        step: Step::Coarse,
                    },
                ),
                (MediaKey::Mute, Action::ToggleMute { device: 42 }),
            ] {
                assert_eq!(
                    decide(
                        key,
                        Phase::Down,
                        Some(Step::Coarse),
                        None,
                        Some(&gate),
                        false,
                        &mut Latch::default()
                    ),
                    Verdict::Act(expected)
                );
            }
        }
    }

    #[test]
    fn brightness_checks_pointer_then_main_display_and_passes_during_reconfiguration() {
        let gate = Gate {
            displays: vec![1, 2],
            main_display: 2,
            ..Gate::default()
        };
        let mut latch = Latch::default();
        let mut down = |cursor, reconfiguring| {
            decide(
                MediaKey::BrightnessDown,
                Phase::Down,
                Some(Step::Fine),
                cursor,
                Some(&gate),
                reconfiguring,
                &mut latch,
            )
        };
        for (cursor, display) in [(Some(1), 1), (None, 2)] {
            assert_eq!(
                down(cursor, false),
                Verdict::Act(Action::Brightness {
                    display,
                    up: false,
                    step: Step::Fine
                })
            );
        }
        for unavailable in [3, 99] {
            assert_eq!(down(Some(unavailable), false), Verdict::Pass);
        }
        assert_eq!(down(Some(1), true), Verdict::Pass);
    }

    #[test]
    fn repeats_and_releases_follow_the_original_down_and_lost_ups_do_not_stick() {
        let gate = Gate {
            volume: Some(8),
            mute: true,
            ..Gate::default()
        };
        let mut latch = Latch::default();
        let mut press = |key, phase, gate| {
            decide(
                key,
                phase,
                Some(Step::Coarse),
                None,
                gate,
                false,
                &mut latch,
            )
        };
        let key = MediaKey::VolumeDown;
        let action = Action::Volume {
            device: 8,
            up: false,
            step: Step::Coarse,
        };
        assert_eq!(press(key, Phase::Up, Some(&gate)), Verdict::Pass);
        assert_eq!(press(key, Phase::Down, None), Verdict::Pass);
        assert_eq!(press(key, Phase::Repeat, Some(&gate)), Verdict::Pass);
        assert_eq!(press(key, Phase::Up, Some(&gate)), Verdict::Pass);
        assert_eq!(press(key, Phase::Down, Some(&gate)), Verdict::Act(action));
        assert_eq!(press(key, Phase::Repeat, None), Verdict::Act(action));
        assert_eq!(press(key, Phase::Up, None), Verdict::Swallow);
        assert_eq!(press(key, Phase::Down, Some(&gate)), Verdict::Act(action));
        assert_eq!(press(key, Phase::Down, None), Verdict::Pass);
        assert_eq!(press(key, Phase::Up, None), Verdict::Pass);
        assert_eq!(
            press(MediaKey::Mute, Phase::Down, Some(&gate)),
            Verdict::Act(Action::ToggleMute { device: 8 })
        );
        assert_eq!(
            press(MediaKey::Mute, Phase::Repeat, Some(&gate)),
            Verdict::Swallow
        );
    }

    #[test]
    fn snaps_to_coarse_boxes_and_clamps_coarse_and_fine_steps() {
        assert_eq!(next_level(0.5, true, Step::Coarse), 9.0 / 16.0);
        assert_eq!(next_level(0.52, true, Step::Coarse), 9.0 / 16.0);
        assert_eq!(next_level(0.55, true, Step::Coarse), 10.0 / 16.0);
        assert_eq!(
            (0..16).fold(0.0, |level, _| next_level(level, true, Step::Coarse)),
            1.0
        );
        assert_eq!(next_level(0.5, false, Step::Coarse), 7.0 / 16.0);
        assert_eq!(next_level(0.5, true, Step::Fine), 33.0 / 64.0);
        assert_eq!(next_level(0.5, false, Step::Fine), 31.0 / 64.0);
        for step in [Step::Coarse, Step::Fine] {
            assert_eq!(next_level(0.0, false, step), 0.0);
            assert_eq!(next_level(1.0, true, step), 1.0);
        }
    }
}
