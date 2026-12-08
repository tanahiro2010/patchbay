use super::MacPlatform;
use crate::{
    audio::{set_muted, set_volume},
    audio_worker::{poll_external_controls, start_external_writer},
};
use patchbay_audio as audio;
use patchbay_core::{
    effects::{AudioEffect, AudioReply, AudioReport, ExternalWrite, Probe, VolumeGesture},
    messages::Report,
};
use patchbay_types::{Control, Controls, Device, Direction};
use patchbay_ui::ReportSink;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};

#[derive(Default)]
struct ControlSlot {
    device: Option<(u32, String)>,
    controls: Controls,
    watcher: Option<audio::Watcher>,
    external_volume: Control<f32>,
    external_muted: Control<bool>,
    external_attempted: bool,
    external_cancelled: Option<Arc<AtomicBool>>,
    external_writer: Option<Sender<ExternalWrite>>,
    volume_revision: Arc<std::sync::atomic::AtomicU64>,
    volume_previewing: bool,
    volume_writes_pending: usize,
    requested_volume: Option<f32>,
    mute_revision: Arc<std::sync::atomic::AtomicU64>,
    mute_writes_pending: usize,
}

fn control_index(direction: Direction) -> usize {
    usize::from(direction == Direction::Output)
}

#[derive(Default)]
pub(super) struct AudioControls {
    slots: [ControlSlot; 2],
    devices: [Option<Device>; 2],
    shown: bool,
    problem: Option<Option<String>>,
}

impl MacPlatform {
    pub(super) fn apply_audio_effect(&mut self, effect: AudioEffect) -> AudioReply {
        let changed = self.apply_audio(effect);
        AudioReply {
            controls: self.audio.slots.each_ref().map(|s| s.controls),
            problem: self.audio.problem.take(),
            changed,
        }
    }

    fn apply_audio(&mut self, effect: AudioEffect) -> bool {
        match effect {
            AudioEffect::Watch { devices, shown } => {
                self.audio.devices = devices;
                self.audio.shown = shown;
                self.update_controls();
            }
            AudioEffect::Open => {
                self.audio.shown = true;
                for slot in &mut self.audio.slots {
                    if let Some(cancelled) = slot.external_cancelled.take() {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                    slot.external_volume = Control::Unavailable;
                    slot.external_muted = Control::Unavailable;
                    slot.external_attempted = false;
                    slot.volume_previewing = false;
                    slot.volume_revision.fetch_add(1, Ordering::Relaxed);
                    slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                }
            }
            AudioEffect::Close => {
                self.audio.shown = false;
                for slot in &mut self.audio.slots {
                    slot.watcher = None;
                    if let Some(cancelled) = slot.external_cancelled.take() {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                }
            }
            AudioEffect::FixtureControls(direction, controls) => {
                self.audio.slots[control_index(direction)].controls = controls
            }
            AudioEffect::SetVolume(direction, value, gesture) => match gesture {
                VolumeGesture::Set => self.set_volume(direction, value),
                VolumeGesture::Drag => self.drag_volume(direction, value),
                VolumeGesture::Finish => self.finish_drag_volume(direction, value),
            },
            AudioEffect::ToggleMute(direction) => self.toggle_mute(direction),
            AudioEffect::Report(report) => return self.audio_report(report),
            AudioEffect::HardwareVolume {
                device,
                uid,
                volume,
                muted,
            } => {
                return self.audio.slots[control_index(Direction::Output)].hardware_volume(
                    self.audio.shown,
                    device,
                    &uid,
                    volume,
                    muted,
                );
            }
        }
        true
    }

    fn audio_report(&mut self, report: AudioReport) -> bool {
        match report {
            AudioReport::ExternalControls {
                identity,
                native,
                controls,
                cancelled,
                volume_revision: volume_revision_snapshot,
                mute_revision: mute_revision_snapshot,
            } => {
                if !self.audio.shown || cancelled.load(Ordering::Relaxed) {
                    return false;
                }
                let slot = &mut self.audio.slots[control_index(Direction::Output)];
                if slot.device.as_ref() != Some(&identity) {
                    return false;
                }
                let mut changed = false;
                if !native.volume.is_available()
                    && !slot.volume_previewing
                    && slot.volume_writes_pending == 0
                    && slot.volume_revision.load(Ordering::Relaxed) == volume_revision_snapshot
                {
                    let volume = controls.volume;
                    changed |= slot.controls.volume != volume || slot.external_volume != volume;
                    slot.external_volume = volume;
                    slot.controls.volume = volume;
                }
                if !native.muted.is_available()
                    && !slot.volume_previewing
                    && slot.volume_writes_pending == 0
                    && slot.mute_writes_pending == 0
                    && slot.mute_revision.load(Ordering::Relaxed) == mute_revision_snapshot
                {
                    let muted = controls.muted;
                    changed |= slot.controls.muted != muted || slot.external_muted != muted;
                    slot.external_muted = muted;
                    slot.controls.muted = muted;
                }
                changed
            }
            AudioReport::PollStopped { identity, cancelled } => {
                let slot = &mut self.audio.slots[control_index(Direction::Output)];
                if slot.device.as_ref() == Some(&identity)
                    && slot
                        .external_cancelled
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, &cancelled))
                {
                    slot.external_cancelled = None;
                    true
                } else {
                    false
                }
            }
            AudioReport::ControlWritten {
                identity,
                request,
                result,
            } => {
                if !self.audio.devices[control_index(Direction::Output)]
                    .as_ref()
                    .is_some_and(|current| current.id == identity.0 && current.uid == identity.1)
                {
                    return true;
                }
                let slot = &mut self.audio.slots[control_index(Direction::Output)];
                match request {
                    ExternalWrite::Volume { value, original } => {
                        slot.finish_external_volume(value, original, result.is_ok());
                        if let Some(next) = slot.requested_volume.take() {
                            let previous = slot.external_volume;
                            let previous_muted = slot.external_muted;
                            self.commit_volume(Direction::Output, next, previous, previous_muted);
                        } else {
                            if result.is_err() {
                                slot.controls.volume = slot.external_volume;
                            }
                            self.audio.problem = Some(result.err());
                        }
                    }
                    ExternalWrite::Mute { muted, original } => {
                        if slot.finish_external_mute(muted, original, result.is_ok()) {
                            self.audio.problem = Some(result.err());
                        }
                    }
                }
                self.update_controls();
                true
            }
        }
    }

    fn update_controls(&mut self) {
        for direction in [Direction::Input, Direction::Output] {
            let device = self.audio.devices[control_index(direction)].clone();
            let identity = device.as_ref().map(|device| (device.id, device.uid.clone()));
            let slot = &mut self.audio.slots[control_index(direction)];
            if slot.device != identity {
                if let Some(cancelled) = slot.external_cancelled.take() {
                    cancelled.store(true, Ordering::Relaxed);
                }
                slot.device = identity.clone();
                slot.watcher = None;
                slot.external_volume = Control::Unavailable;
                slot.external_muted = Control::Unavailable;
                slot.external_attempted = false;
                slot.external_writer = None;
                slot.volume_previewing = false;
                slot.volume_writes_pending = 0;
                slot.requested_volume = None;
                slot.mute_writes_pending = 0;
                slot.volume_revision.fetch_add(1, Ordering::Relaxed);
                slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                slot.controls = Controls::default();
            }
            if let Some(device) = device.as_ref() {
                let native = audio::native_controls(device);
                let local_volume = (slot.volume_previewing || slot.volume_writes_pending > 0)
                    .then_some(slot.controls.volume);
                let local_muted = (slot.mute_writes_pending > 0
                    || (direction == Direction::Output
                        && (slot.volume_previewing || slot.volume_writes_pending > 0)))
                    .then_some(slot.controls.muted);
                slot.controls = native;
                if let Some(local_volume) = local_volume {
                    slot.controls.volume = local_volume;
                } else if native.volume.is_available() {
                    slot.external_volume = Control::Unavailable;
                } else if direction == Direction::Output {
                    slot.controls.volume = slot.external_volume;
                }
                if let Some(local_muted) = local_muted {
                    slot.controls.muted = local_muted;
                } else if native.muted.is_available() {
                    slot.external_muted = Control::Unavailable;
                } else if direction == Direction::Output {
                    slot.controls.muted = slot.external_muted;
                }
                if self.audio.shown
                    && slot.watcher.is_none()
                    && (native.volume.is_available() || native.muted.is_available())
                {
                    let handle = self.handle.clone();
                    slot.watcher = audio::watch_controls(device, native, move || {
                        handle.report(Report::ControlsChanged);
                    })
                    .ok();
                }
                if self.audio.shown
                    && direction == Direction::Output
                    && (!native.volume.is_available() || !native.muted.is_available())
                    && !slot.external_attempted
                {
                    let handle = self.handle.clone();
                    slot.external_attempted = true;
                    let cancelled = Arc::new(AtomicBool::new(false));
                    slot.external_cancelled = Some(cancelled.clone());
                    if let Some(identity) = identity.clone() {
                        poll_external_controls(
                            handle,
                            device.clone(),
                            identity,
                            cancelled,
                            slot.volume_revision.clone(),
                            slot.mute_revision.clone(),
                        );
                    }
                }
            }
        }
    }

    fn set_volume(&mut self, direction: Direction, value: f32) {
        let value = normalize_volume(direction, value);
        let controls = self.audio.slots[control_index(direction)].controls;
        if !needs_volume_write(direction, controls, value) {
            return;
        }
        let slot = &mut self.audio.slots[control_index(direction)];
        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
        slot.controls.volume = Control::Known(value);
        if direction == Direction::Output && slot.controls.muted.is_available() {
            slot.mute_revision.fetch_add(1, Ordering::Relaxed);
            slot.controls.muted = Control::Known(value == 0.0);
        }
        self.commit_volume(direction, value, controls.volume, controls.muted);
    }

    fn drag_volume(&mut self, direction: Direction, value: f32) {
        self.audio.slots[control_index(direction)].volume_previewing = true;
        self.set_volume(direction, value);
    }

    fn finish_drag_volume(&mut self, direction: Direction, value: f32) {
        let slot = &mut self.audio.slots[control_index(direction)];
        slot.volume_previewing = false;
        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
        self.set_volume(direction, value);
    }

    fn commit_volume(
        &mut self,
        direction: Direction,
        value: f32,
        original: Control<f32>,
        original_muted: Control<bool>,
    ) {
        let Some(device) = self.audio.devices[control_index(direction)].clone() else {
            return;
        };
        let uses_external =
            direction == Direction::Output && !self.native_controls(&device).volume.is_available();
        if uses_external {
            let handle = self.handle.clone();
            let identity = (device.id, device.uid.clone());
            let slot = &mut self.audio.slots[control_index(direction)];
            if slot.volume_writes_pending > 0 {
                slot.requested_volume = Some(value);
                return;
            }
            let writer = slot
                .external_writer
                .get_or_insert_with(|| start_external_writer(handle, device, identity));
            if writer.send(ExternalWrite::Volume { value, original }).is_err() {
                slot.external_writer = None;
                slot.controls.volume = if slot.external_volume.is_available() {
                    slot.external_volume
                } else {
                    original
                };
                slot.controls.muted = if slot.external_muted.is_available() {
                    slot.external_muted
                } else {
                    original_muted
                };
                self.audio.problem = Some(Some("Output volume control stopped responding".to_owned()));
            } else {
                slot.volume_writes_pending = slot.volume_writes_pending.saturating_add(1);
            }
        } else {
            let write_result = set_volume(&device, value);
            self.audio.problem = Some(write_result.as_ref().err().cloned());
            if write_result.is_err() {
                let slot = &mut self.audio.slots[control_index(direction)];
                slot.controls.volume = original;
                slot.controls.muted = original_muted;
            } else if let Some(target_muted) = external_mute_sync_target(
                direction,
                self.native_controls(&device).muted,
                original_muted,
                value,
            ) {
                self.enqueue_external_mute(direction, device, target_muted, original_muted);
            }
            self.update_controls();
        }
    }

    fn enqueue_external_mute(
        &mut self,
        direction: Direction,
        device: Device,
        next: bool,
        original: Control<bool>,
    ) {
        let handle = self.handle.clone();
        let identity = (device.id, device.uid.clone());
        let slot = &mut self.audio.slots[control_index(direction)];
        let writer = slot
            .external_writer
            .get_or_insert_with(|| start_external_writer(handle, device, identity))
            .clone();
        if slot.queue_external_mute(&writer, next, original).is_err() {
            slot.external_writer = None;
            slot.controls.muted = if slot.external_muted.is_available() {
                slot.external_muted
            } else {
                original
            };
            self.audio.problem = Some(Some("External control writer stopped unexpectedly".to_owned()));
        }
    }

    fn toggle_mute(&mut self, direction: Direction) {
        let slot = &self.audio.slots[control_index(direction)];
        let Some(next) = next_toggle_mute(slot.controls, direction, slot.requested_volume) else {
            return;
        };
        let muted = slot.controls.muted;
        if let Some(device) = self.audio.devices[control_index(direction)].clone() {
            let native = self.native_controls(&device);
            if mute_uses_external_writer(direction, native) {
                self.enqueue_external_mute(direction, device, next, muted);
            } else {
                self.audio.problem = Some(set_muted(&device, next).err());
            }
            self.update_controls();
        }
    }
}

impl ControlSlot {
    fn finish_external_volume(&mut self, value: f32, original: Control<f32>, ok: bool) {
        self.volume_revision.fetch_add(1, Ordering::Relaxed);
        self.mute_revision.fetch_add(1, Ordering::Relaxed);
        self.volume_writes_pending = self.volume_writes_pending.saturating_sub(1);
        if ok {
            self.external_volume = Control::Known(value);
            if self.external_muted.is_available() {
                self.external_muted = Control::Known(value == 0.0);
            }
        } else if !self.external_volume.is_available() {
            self.external_volume = original;
        }
    }

    fn finish_external_mute(&mut self, muted: bool, original: Control<bool>, ok: bool) -> bool {
        self.mute_revision.fetch_add(1, Ordering::Relaxed);
        self.mute_writes_pending = self.mute_writes_pending.saturating_sub(1);
        if ok {
            self.external_muted = Control::Known(muted);
        } else if !self.external_muted.is_available() {
            self.external_muted = original;
        }
        if self.mute_writes_pending == 0 {
            if !self.volume_previewing && self.volume_writes_pending == 0 {
                self.controls.muted = self.external_muted;
            }
            true
        } else {
            false
        }
    }

    fn queue_external_mute(
        &mut self,
        writer: &Sender<ExternalWrite>,
        next: bool,
        original: Control<bool>,
    ) -> Result<(), ()> {
        if let Some(value) = self.requested_volume.take() {
            let volume_original = self.external_volume;
            writer
                .send(ExternalWrite::Volume {
                    value,
                    original: volume_original,
                })
                .map_err(|_| {
                    self.requested_volume = Some(value);
                })?;
            self.volume_writes_pending = self.volume_writes_pending.saturating_add(1);
        }
        self.mute_revision.fetch_add(1, Ordering::Relaxed);
        self.controls.muted = Control::Known(next);
        writer
            .send(ExternalWrite::Mute {
                muted: next,
                original,
            })
            .map_err(|_| ())?;
        self.mute_writes_pending = self.mute_writes_pending.saturating_add(1);
        Ok(())
    }

    fn hardware_volume(
        &mut self,
        shown: bool,
        device: u32,
        uid: &str,
        volume: Option<f32>,
        muted: Option<bool>,
    ) -> bool {
        if !shown
            || !self
                .device
                .as_ref()
                .is_some_and(|(id, current)| *id == device && current == uid)
            || self.volume_previewing
            || self.volume_writes_pending != 0
            || self.mute_writes_pending != 0
            || self.requested_volume.is_some()
        {
            return false;
        }
        self.volume_revision.fetch_add(1, Ordering::Relaxed);
        self.controls.volume = Control::available(volume);
        self.external_volume = self.controls.volume;
        if let Some(muted) = muted {
            self.mute_revision.fetch_add(1, Ordering::Relaxed);
            self.controls.muted = Control::Known(muted);
            self.external_muted = self.controls.muted;
        }
        true
    }
}

const ZERO_VOLUME_THRESHOLD: f32 = 0.005;

fn normalize_volume(direction: Direction, value: f32) -> f32 {
    if !value.is_finite() {
        return value;
    }
    let clamped = value.clamp(0.0, 1.0);
    if direction == Direction::Output && clamped < ZERO_VOLUME_THRESHOLD {
        0.0
    } else {
        clamped
    }
}

fn needs_volume_write(direction: Direction, controls: Controls, value: f32) -> bool {
    if !controls.volume.is_available() || !value.is_finite() {
        return false;
    }
    let mute_sync_needed = direction == Direction::Output
        && matches!(controls.muted, Control::Known(muted) if muted != (value == 0.0));
    controls.volume != Control::Known(value) || mute_sync_needed
}

fn external_mute_sync_target(
    direction: Direction,
    native_muted: Control<bool>,
    current_muted: Control<bool>,
    value: f32,
) -> Option<bool> {
    if direction != Direction::Output || native_muted.is_available() || !current_muted.is_available() {
        return None;
    }
    let target = value == 0.0;
    (current_muted != Control::Known(target)).then_some(target)
}

fn mute_uses_external_writer(direction: Direction, native: Controls) -> bool {
    direction == Direction::Output && (!native.muted.is_available() || !native.volume.is_available())
}

fn next_toggle_mute(controls: Controls, direction: Direction, pending_volume: Option<f32>) -> Option<bool> {
    if !controls.muted.is_available() {
        return None;
    }
    let effective_muted = match pending_volume {
        Some(value) if direction == Direction::Output => value == 0.0,
        _ => controls.muted.value().unwrap_or(false),
    };
    Some(!effective_muted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coalesced_slider_write_takes_precedence_over_a_hardware_key() {
        let mut slot = ControlSlot {
            device: Some((1, "display".into())),
            requested_volume: Some(0.7),
            ..ControlSlot::default()
        };
        assert!(!slot.hardware_volume(true, 1, "display", Some(0.3), Some(false)));
        assert_eq!(slot.controls, Controls::default());
        slot.requested_volume = None;
        assert!(slot.hardware_volume(true, 1, "display", Some(0.3), Some(false)));
        assert_eq!(slot.controls.volume, Control::Known(0.3));
    }

    #[test]
    fn volume_write_syncs_output_mute_even_at_the_same_level() {
        let zero_unmuted = Controls {
            volume: Control::Known(0.0),
            muted: Control::Known(false),
        };
        let zero_muted = Controls {
            volume: Control::Known(0.0),
            muted: Control::Known(true),
        };
        let half_muted = Controls {
            volume: Control::Known(0.5),
            muted: Control::Known(true),
        };
        let half_unmuted = Controls {
            volume: Control::Known(0.5),
            muted: Control::Known(false),
        };

        assert_eq!(normalize_volume(Direction::Output, 0.004), 0.0);
        assert_eq!(normalize_volume(Direction::Output, 0.005), 0.005);
        assert_eq!(normalize_volume(Direction::Input, 0.004), 0.004);
        assert!(needs_volume_write(Direction::Output, zero_unmuted, 0.0));
        assert!(!needs_volume_write(Direction::Output, zero_muted, 0.0));
        assert!(needs_volume_write(Direction::Output, half_muted, 0.5));
        assert!(!needs_volume_write(Direction::Output, half_unmuted, 0.5));
        assert!(!needs_volume_write(Direction::Input, zero_unmuted, 0.0));
    }

    #[test]
    fn native_volume_with_external_mute_syncs_ddc_mute_only_when_needed() {
        assert_eq!(
            external_mute_sync_target(Direction::Output, Control::Unavailable, Control::Known(true), 0.5),
            Some(false)
        );
        assert_eq!(
            external_mute_sync_target(
                Direction::Output,
                Control::Unavailable,
                Control::Known(false),
                0.0
            ),
            Some(true)
        );
        assert_eq!(
            external_mute_sync_target(
                Direction::Output,
                Control::Unavailable,
                Control::Known(false),
                0.5
            ),
            None
        );
        assert_eq!(
            external_mute_sync_target(Direction::Output, Control::Known(true), Control::Known(true), 0.5),
            None
        );
        assert_eq!(
            external_mute_sync_target(Direction::Input, Control::Unavailable, Control::Known(true), 0.5),
            None
        );
    }

    #[test]
    fn external_mute_flushes_coalesced_volume_before_sending_mute() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut slot = ControlSlot {
            device: Some((1, "display".into())),
            external_volume: Control::Known(0.3),
            volume_writes_pending: 1,
            requested_volume: Some(0.6),
            ..ControlSlot::default()
        };

        slot.queue_external_mute(&sender, true, Control::Known(false))
            .unwrap();

        assert_eq!(slot.requested_volume, None);
        assert_eq!(slot.volume_writes_pending, 2);
        assert_eq!(slot.mute_writes_pending, 1);
        assert_eq!(slot.controls.muted, Control::Known(true));

        let queued: Vec<_> = receiver.try_iter().collect();
        assert!(matches!(
            queued.as_slice(),
            [
                ExternalWrite::Volume { value, .. },
                ExternalWrite::Mute { muted: true, .. }
            ] if (*value - 0.6).abs() < f32::EPSILON
        ));
    }

    #[test]
    fn mute_uses_external_writer_whenever_output_volume_or_mute_is_external() {
        let native_both = Controls {
            volume: Control::Known(0.5),
            muted: Control::Known(false),
        };
        let ddc_volume_native_mute = Controls {
            volume: Control::Unavailable,
            muted: Control::Known(false),
        };
        let native_volume_ddc_mute = Controls {
            volume: Control::Known(0.5),
            muted: Control::Unavailable,
        };
        let ddc_both = Controls::default();

        assert!(!mute_uses_external_writer(Direction::Output, native_both));
        assert!(mute_uses_external_writer(
            Direction::Output,
            ddc_volume_native_mute
        ));
        assert!(mute_uses_external_writer(
            Direction::Output,
            native_volume_ddc_mute
        ));
        assert!(mute_uses_external_writer(Direction::Output, ddc_both));
        assert!(!mute_uses_external_writer(Direction::Input, ddc_both));
    }

    #[test]
    fn toggle_mute_accounts_for_pending_zero_volume_write() {
        let unmuted = Controls {
            volume: Control::Known(0.0),
            muted: Control::Known(false),
        };
        assert_eq!(
            next_toggle_mute(unmuted, Direction::Output, Some(0.0)),
            Some(false)
        );
        assert_eq!(
            next_toggle_mute(unmuted, Direction::Output, Some(0.5)),
            Some(true)
        );
        assert_eq!(next_toggle_mute(unmuted, Direction::Output, None), Some(true));
        assert_eq!(next_toggle_mute(unmuted, Direction::Input, Some(0.0)), Some(true));
    }

    #[test]
    fn older_mute_completion_does_not_overwrite_mute_owned_by_pending_volume() {
        let mut slot = ControlSlot {
            controls: Controls {
                volume: Control::Known(0.5),
                muted: Control::Known(false),
            },
            external_muted: Control::Known(false),
            volume_writes_pending: 1,
            mute_writes_pending: 1,
            ..ControlSlot::default()
        };

        assert!(slot.finish_external_mute(true, Control::Known(false), true));
        assert_eq!(slot.external_muted, Control::Known(true));
        assert_eq!(slot.controls.muted, Control::Known(false));
        assert_eq!(
            next_toggle_mute(slot.controls, Direction::Output, None),
            Some(true)
        );

        slot.volume_writes_pending = 0;
        slot.mute_writes_pending = 1;
        assert!(slot.finish_external_mute(true, Control::Known(false), true));
        assert_eq!(slot.controls.muted, Control::Known(true));

        slot.external_muted = Control::Known(false);
        slot.controls.muted = Control::Known(true);
        slot.mute_writes_pending = 1;
        assert!(slot.finish_external_mute(true, Control::Known(true), false));
        assert_eq!(slot.controls.muted, Control::Known(false));
    }

    #[test]
    fn external_volume_completion_advances_mute_revision_to_reject_stale_polls() {
        let mut slot = ControlSlot {
            external_muted: Control::Known(true),
            volume_writes_pending: 1,
            ..ControlSlot::default()
        };
        let poll_mute_revision = slot.mute_revision.load(Ordering::Relaxed);

        slot.finish_external_volume(0.5, Control::Known(0.0), true);

        assert_eq!(slot.external_volume, Control::Known(0.5));
        assert_eq!(slot.external_muted, Control::Known(false));
        assert_ne!(slot.mute_revision.load(Ordering::Relaxed), poll_mute_revision);
    }
}
