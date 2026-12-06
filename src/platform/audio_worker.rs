use super::Desktop;
use crate::{
    audio::{self, Control, Device, Direction},
    audio_worker::{poll_external_controls, start_external_writer},
    effects::{AudioEffect, AudioReply, AudioReport, ExternalWrite, Probe, VolumeGesture},
    messages::{Report, ReportSink},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};

#[derive(Default)]
struct ControlSlot {
    device: Option<(u32, String)>,
    controls: audio::Controls,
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

impl Desktop {
    pub fn audio_effect(&mut self, effect: AudioEffect) -> AudioReply {
        #[cfg(test)]
        self.performed.push(match &effect {
            AudioEffect::Watch { .. } => "watch",
            AudioEffect::Open => "start controls",
            AudioEffect::Close => "stop controls",
            AudioEffect::SetVolume(..) => "volume",
            AudioEffect::ToggleMute(_) => "mute",
            AudioEffect::FixtureControls(..) => "fixture controls",
            AudioEffect::Report(_) => "audio report",
            AudioEffect::HardwareVolume { .. } => "hardware volume",
        });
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
            AudioReport::PollStopped {
                identity,
                cancelled,
            } => {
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
                        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
                        slot.volume_writes_pending = slot.volume_writes_pending.saturating_sub(1);
                        if result.is_ok() {
                            slot.external_volume = Control::Known(value);
                        } else if !slot.external_volume.is_available() {
                            slot.external_volume = original;
                        }
                        if let Some(next) = slot.requested_volume.take() {
                            let previous = slot.external_volume;
                            self.commit_volume(Direction::Output, next, previous);
                        } else {
                            if result.is_err() {
                                slot.controls.volume = slot.external_volume;
                            }
                            self.audio.problem = Some(result.err());
                        }
                    }
                    ExternalWrite::Mute { muted, original } => {
                        slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                        slot.mute_writes_pending = slot.mute_writes_pending.saturating_sub(1);
                        if result.is_ok() {
                            slot.external_muted = Control::Known(muted);
                        } else if !slot.external_muted.is_available() {
                            slot.external_muted = original;
                        }
                        if slot.mute_writes_pending == 0 {
                            slot.controls.muted = slot.external_muted;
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
            let identity = device
                .as_ref()
                .map(|device| (device.id, device.uid.clone()));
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
                slot.controls = if !self.live && device.is_some() {
                    audio::Controls {
                        volume: Control::Known(0.65),
                        muted: Control::Known(false),
                    }
                } else {
                    audio::Controls::default()
                };
            }
            if self.live
                && let Some(device) = device.as_ref()
            {
                let native = audio::native_controls(device);
                let local_volume = (slot.volume_previewing || slot.volume_writes_pending > 0)
                    .then_some(slot.controls.volume);
                let local_muted = (slot.mute_writes_pending > 0).then_some(slot.controls.muted);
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
                    && let Some(handle) = self.handle.clone()
                {
                    slot.watcher = audio::watch_controls(device, native, move || {
                        handle.report(Report::ControlsChanged);
                    })
                    .ok();
                }
                if self.audio.shown
                    && direction == Direction::Output
                    && (!native.volume.is_available() || !native.muted.is_available())
                    && !slot.external_attempted
                    && let Some(handle) = self.handle.clone()
                {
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
        let value = value.clamp(0.0, 1.0);
        let current = self.audio.slots[control_index(direction)].controls.volume;
        if !current.is_available() || !value.is_finite() || current == Control::Known(value) {
            return;
        }
        let slot = &mut self.audio.slots[control_index(direction)];
        slot.volume_revision.fetch_add(1, Ordering::Relaxed);
        slot.controls.volume = Control::Known(value);
        self.commit_volume(direction, value, current);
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

    fn commit_volume(&mut self, direction: Direction, value: f32, original: Control<f32>) {
        if !self.live {
            return;
        }
        let Some(device) = self.audio.devices[control_index(direction)].clone() else {
            return;
        };
        let uses_external =
            direction == Direction::Output && !self.native_controls(&device).volume.is_available();
        if uses_external {
            let Some(handle) = self.handle.clone() else {
                self.audio.slots[control_index(direction)].controls.volume = original;
                return;
            };
            let identity = (device.id, device.uid.clone());
            let slot = &mut self.audio.slots[control_index(direction)];
            if slot.volume_writes_pending > 0 {
                slot.requested_volume = Some(value);
                return;
            }
            let writer = slot
                .external_writer
                .get_or_insert_with(|| start_external_writer(handle, device, identity));
            if writer
                .send(ExternalWrite::Volume { value, original })
                .is_err()
            {
                slot.external_writer = None;
                slot.controls.volume = if slot.external_volume.is_available() {
                    slot.external_volume
                } else {
                    original
                };
                self.audio.problem =
                    Some(Some("Output volume control stopped responding".to_owned()));
            } else {
                slot.volume_writes_pending = slot.volume_writes_pending.saturating_add(1);
            }
        } else {
            self.audio.problem = Some(audio::set_volume(&device, value).err());
            if self.audio.problem.as_ref().is_some_and(Option::is_some) {
                self.audio.slots[control_index(direction)].controls.volume = original;
            }
            self.update_controls();
        }
    }

    fn toggle_mute(&mut self, direction: Direction) {
        let muted = self.audio.slots[control_index(direction)].controls.muted;
        if !muted.is_available() {
            return;
        }
        let next = !muted.value().unwrap_or(false);
        if !self.live {
            self.audio.slots[control_index(direction)].controls.muted = Control::Known(next);
        } else if let Some(device) = self.audio.devices[control_index(direction)].clone() {
            if direction == Direction::Output && !self.native_controls(&device).muted.is_available()
            {
                let Some(handle) = self.handle.clone() else {
                    return;
                };
                let identity = (device.id, device.uid.clone());
                let slot = &mut self.audio.slots[control_index(direction)];
                slot.mute_revision.fetch_add(1, Ordering::Relaxed);
                slot.controls.muted = Control::Known(next);
                let writer = slot
                    .external_writer
                    .get_or_insert_with(|| start_external_writer(handle, device, identity));
                if writer
                    .send(ExternalWrite::Mute {
                        muted: next,
                        original: muted,
                    })
                    .is_err()
                {
                    slot.external_writer = None;
                    slot.controls.muted = if slot.external_muted.is_available() {
                        slot.external_muted
                    } else {
                        muted
                    };
                    self.audio.problem = Some(Some(
                        "External control writer stopped unexpectedly".to_owned(),
                    ));
                } else {
                    slot.mute_writes_pending = slot.mute_writes_pending.saturating_add(1);
                }
            } else {
                self.audio.problem = Some(audio::set_muted(&device, next).err());
            }
            self.update_controls();
        }
    }
}

impl ControlSlot {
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
        assert_eq!(slot.controls, audio::Controls::default());
        slot.requested_volume = None;
        assert!(slot.hardware_volume(true, 1, "display", Some(0.3), Some(false)));
        assert_eq!(slot.controls.volume, Control::Known(0.3));
    }
}
