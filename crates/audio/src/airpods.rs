// Adapted from Airband by Kaeden Murphy (MIT), https://github.com/kaedendev/airband
// Copyright (c) 2026 Kaeden Murphy
//
// Permission is hereby granted, free of charge, to any person obtaining a copy of this software
// and associated documentation files (the "Software"), to deal in the Software without
// restriction, including without limitation the rights to use, copy, modify, merge, publish,
// distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
// Software is furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all copies or
// substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
// BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
// NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
// DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

use objc2_core_audio::{
    kAudioDevicePropertyDeviceIsRunningSomewhere as DEVICE_RUNNING,
    kAudioDevicePropertyNominalSampleRate as NOMINAL_SAMPLE_RATE,
    kAudioDevicePropertyRelatedDevices as RELATED_DEVICES,
};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

use super::{
    AudioObjectId, AudioObjectPropertyAddress, AudioObjectPropertyElement as Element,
    AudioObjectPropertyScope as Scope, AudioObjectPropertySelector as Selector, ELEMENT_MAIN as MAIN,
    PROPERTY_DEFAULT_INPUT as DEFAULT_INPUT, PROPERTY_DEFAULT_OUTPUT as DEFAULT_OUTPUT,
    PROPERTY_DEVICES as DEVICES, PROPERTY_MUTE as MUTE, PROPERTY_STREAMS as DEVICE_STREAMS,
    PROPERTY_UID as DEVICE_UID, PROPERTY_VOLUME_SCALAR as VOLUME_SCALAR, SCOPE_GLOBAL as GLOBAL,
    SCOPE_INPUT as INPUT, SCOPE_OUTPUT as OUTPUT, SYSTEM_OBJECT, Watcher, get_array, get_cf_string,
    get_cf_string_with_error, get_property, has_property, property_is_settable as is_settable,
    read_output_mute_value, read_property, set_property_value as set_property, sync_output_mute_value,
    watch_properties,
};

use super::{
    PROPERTY_IS_ALIVE as DEVICE_ALIVE, PROPERTY_TRANSPORT as TRANSPORT_TYPE,
    TRANSPORT_BLUETOOTH as BLUETOOTH_TRANSPORT, TRANSPORT_BLUETOOTH_LE as BLUETOOTH_LE_TRANSPORT,
};

const STEREO_HFP_SUPPORTED: Selector = fourcc(*b"shsp");
// spellchecker:off
const STEREO_HFP_ALLOWED: Selector = fourcc(*b"shal");
// spellchecker:on
const BLUETOOTH_FORMAT: Selector = fourcc(*b"btfo");
const CURRENT_PROFILE: Selector = fourcc(*b"avcp");
const A2DP_PROFILE: u32 = fourcc(*b"tacl");
const STEREO_HFP_PROFILE: u32 = fourcc(*b"tsco");
const FORMAT_DICTIONARY_KEY: &str = "kBluetoothAudioDevicePropertyFormat";

const VOLUME_SETTLE: Duration = Duration::from_millis(1_200);
const ROUTE_SETTLE_TIMEOUT: Duration = Duration::from_millis(1_500);
const ROUTE_POLL_INTERVAL: Duration = Duration::from_millis(20);

use patchbay_types::airpods::Status;

#[derive(Clone, Debug)]
struct Headset {
    output_id: AudioObjectId,
    input_id: AudioObjectId,
    uid: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum VolumeSnapshot {
    Stereo { left: f32, right: f32 },
    Main(f32),
}

impl VolumeSnapshot {
    fn main_level(self) -> f32 {
        match self {
            Self::Stereo { left, right } => (left + right) * 0.5,
            Self::Main(level) => level,
        }
    }

    fn stereo_levels(self) -> (f32, f32) {
        match self {
            Self::Stereo { left, right } => (left, right),
            Self::Main(level) => (level, level),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SavedAudio {
    volume: VolumeSnapshot,
    muted: Option<bool>,
}

impl SavedAudio {
    fn restored_mute(self) -> Option<bool> {
        if self.volume.main_level() == 0.0 {
            Some(true)
        } else {
            self.muted
        }
    }
}

struct Lease {
    headset: Headset,
    volume: SavedAudio,
    guard: Option<ListenerToken>,
    high_rate_since: Option<Instant>,
    active: bool,
    settled: bool,
    owned: bool,
    release_volume: Option<SavedAudio>,
}

pub struct StereoHfp {
    lease: Option<Lease>,
}

impl StereoHfp {
    pub fn new() -> Self {
        Self { lease: None }
    }

    pub fn update(&mut self, enabled: bool) -> Result<Status, String> {
        if !enabled {
            return self.disable();
        }

        let candidate = find_default_headset()?;
        let lease_mismatch = self.lease.as_ref().is_some_and(|lease| {
            candidate.as_ref().is_none_or(|candidate| {
                candidate.output_id != lease.headset.output_id
                    || candidate.input_id != lease.headset.input_id
                    || candidate.uid != lease.headset.uid
            })
        });
        if lease_mismatch {
            if self.lease.as_ref().is_some_and(|lease| lease.owned) {
                let released = release_lease(self.lease.as_mut().unwrap(), true)?;
                if !released {
                    return waiting_for_idle(&self.lease.as_ref().unwrap().headset);
                }
            }
            self.lease = None;
        }

        let Some(candidate) = candidate else {
            return Ok(Status::Unavailable);
        };

        let default_input = get_property::<u32>(SYSTEM_OBJECT, DEFAULT_INPUT, GLOBAL).ok();
        let mic_running = is_running(candidate.input_id).unwrap_or(false);
        if !headset_mic_selected_or_running(candidate.input_id, default_input, mic_running) {
            if let Some(lease) = self.lease.as_mut() {
                if lease.owned {
                    let released = release_lease(lease, true)?;
                    if !released {
                        return waiting_for_idle(&lease.headset);
                    }
                }
                self.lease = None;
            }
            return Ok(Status::Armed);
        }

        if let Some(lease) = self.lease.as_mut() {
            if !lease.owned && current_profile(lease.headset.output_id)? != STEREO_HFP_PROFILE {
                self.lease = None;
            } else {
                return update_lease(lease);
            }
        }

        match current_profile(candidate.output_id)? {
            STEREO_HFP_PROFILE => {
                if is_high_stereo(candidate.output_id)? {
                    let volume = read_writable_audio(candidate.output_id)?;
                    self.lease = Some(Lease {
                        headset: candidate,
                        volume,
                        guard: None,
                        high_rate_since: None,
                        active: true,
                        settled: true,
                        owned: false,
                        release_volume: None,
                    });
                    return Ok(Status::Active);
                }
                return Ok(Status::Unavailable);
            }
            A2DP_PROFILE => {}
            _ => return Ok(Status::Unavailable),
        }

        if is_running(candidate.output_id)? {
            return Ok(Status::WaitingForPlaybackPause);
        }
        if is_running(candidate.input_id)? {
            return Ok(Status::WaitingForMicrophonePause);
        }

        let volume = read_writable_audio(candidate.output_id)?;
        let guard = ListenerToken::install(candidate.output_id, &candidate.uid)?;
        if !matches_uid(candidate.output_id, &candidate.uid)? {
            drop(guard);
            return Ok(Status::Unavailable);
        }
        if let Err(error) = set_bluetooth_format(candidate.output_id, 1) {
            drop(guard);
            return Err(error);
        }

        self.lease = Some(Lease {
            headset: candidate,
            volume,
            guard: Some(guard),
            high_rate_since: None,
            active: false,
            settled: false,
            owned: true,
            release_volume: None,
        });
        Ok(Status::Armed)
    }

    fn disable(&mut self) -> Result<Status, String> {
        if self.lease.is_none() {
            return Ok(Status::Disabled);
        }
        if release_lease(self.lease.as_mut().unwrap(), true)? {
            self.lease = None;
            Ok(Status::Disabled)
        } else {
            waiting_for_idle(&self.lease.as_ref().unwrap().headset)
        }
    }
}

impl Default for StereoHfp {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for StereoHfp {
    fn drop(&mut self) {
        if let Some(mut lease) = self.lease.take()
            && should_release_on_drop(lease.owned)
        {
            let _ = release_lease(&mut lease, false);
        }
    }
}

fn should_release_on_drop(owned: bool) -> bool {
    owned
}

fn update_lease(lease: &mut Lease) -> Result<Status, String> {
    if !matches_uid(lease.headset.output_id, &lease.headset.uid)? {
        lease.guard.take();
        return Ok(Status::Unavailable);
    }

    match current_profile(lease.headset.output_id)? {
        A2DP_PROFILE => {
            if lease.active || lease.settled {
                lease.active = false;
                lease.settled = false;
                lease.high_rate_since = None;
            }
            let generation = lease.guard.as_ref().map(|guard| guard.state.hfp_generation());
            let audio = read_writable_audio(lease.headset.output_id)?;
            if current_profile(lease.headset.output_id)? != A2DP_PROFILE {
                return Ok(Status::Stabilizing);
            }
            if lease.guard.is_none() {
                lease.guard = Some(ListenerToken::install(
                    lease.headset.output_id,
                    &lease.headset.uid,
                )?);
            }
            if let Some(guard) = &lease.guard {
                let expected = generation.unwrap_or(0);
                if guard.state.commit_a2dp_audio(expected, audio) {
                    lease.volume = audio;
                } else {
                    return Ok(Status::Stabilizing);
                }
            } else {
                lease.volume = audio;
            }
            lease.high_rate_since = None;
            Ok(Status::Armed)
        }
        STEREO_HFP_PROFILE => {
            let rate = nominal_sample_rate(lease.headset.output_id)?;
            if lease.settled {
                return Ok(if lease.active && is_48khz(rate) {
                    Status::Active
                } else {
                    Status::Unavailable
                });
            }

            if lease.guard.is_none() {
                lease.guard = Some(ListenerToken::install(
                    lease.headset.output_id,
                    &lease.headset.uid,
                )?);
            }
            if let Some(guard) = &lease.guard {
                if let Some(latest) = guard.state.take_a2dp_audio() {
                    lease.volume = latest;
                }
                guard.state.mark_stereo_hfp();
                clamp_volume(lease.headset.output_id)?;
            }

            if is_48khz(rate) {
                let started = lease.high_rate_since.get_or_insert_with(Instant::now);
                if started.elapsed() < VOLUME_SETTLE {
                    return Ok(Status::Stabilizing);
                }
                if let Some(guard) = lease.guard.take() {
                    if let Some(latest) = guard.state.take_a2dp_audio() {
                        lease.volume = latest;
                    }
                    guard.state.enabled.store(false, Ordering::Release);
                    drop(guard);
                }
                restore_audio(lease.headset.output_id, lease.volume)?;
                lease.active = true;
                lease.settled = true;
                Ok(Status::Active)
            } else {
                lease.high_rate_since = None;
                if let Some(guard) = &lease.guard
                    && guard
                        .state
                        .elapsed()
                        .is_some_and(|elapsed| elapsed >= VOLUME_SETTLE)
                {
                    if let Some(latest) = guard.state.take_a2dp_audio() {
                        lease.volume = latest;
                    }
                    guard.state.enabled.store(false, Ordering::Release);
                    drop(lease.guard.take());
                    restore_audio(lease.headset.output_id, lease.volume)?;
                    lease.settled = true;
                }
                Ok(if lease.settled {
                    Status::Unavailable
                } else {
                    Status::Stabilizing
                })
            }
        }
        _ => Ok(Status::Unavailable),
    }
}

fn release_lease(lease: &mut Lease, wait_for_idle: bool) -> Result<bool, String> {
    match matches_uid(lease.headset.output_id, &lease.headset.uid) {
        Ok(true) => {}
        Ok(false) => {
            lease.guard.take();
            return Ok(true);
        }
        Err(error) => return Err(error),
    }

    if wait_for_idle {
        if is_running(lease.headset.output_id)? {
            return Ok(false);
        }
        if is_running(lease.headset.input_id)? {
            return Ok(false);
        }
    }

    let profile = current_profile(lease.headset.output_id)?;
    if profile == STEREO_HFP_PROFILE {
        if lease.release_volume.is_none() {
            lease.release_volume = Some(if lease.active {
                read_writable_audio(lease.headset.output_id)?
            } else {
                if let Some(guard) = &lease.guard
                    && let Some(latest) = guard.state.take_a2dp_audio()
                {
                    lease.volume = latest;
                }
                lease.volume
            });
        }
        clamp_volume(lease.headset.output_id)?;
    } else if profile != A2DP_PROFILE {
        return Err("Could not identify the current AirPods Bluetooth profile".to_owned());
    }

    set_bluetooth_format(lease.headset.output_id, 0)?;
    if profile == STEREO_HFP_PROFILE {
        let deadline = Instant::now() + ROUTE_SETTLE_TIMEOUT;
        loop {
            if current_profile(lease.headset.output_id)? == A2DP_PROFILE {
                break;
            }
            if Instant::now() >= deadline {
                return Err("AirPods did not return to A2DP after disabling Stereo HFP".to_owned());
            }
            thread::sleep(ROUTE_POLL_INTERVAL);
        }
    }
    if let Some(volume) = lease.release_volume {
        restore_audio(lease.headset.output_id, volume)?;
        lease.release_volume = None;
    }

    if let Some(guard) = lease.guard.take() {
        guard.state.enabled.store(false, Ordering::Release);
    }
    Ok(true)
}

fn waiting_for_idle(headset: &Headset) -> Result<Status, String> {
    if is_running(headset.output_id)? {
        Ok(Status::WaitingForPlaybackPause)
    } else {
        Ok(Status::WaitingForMicrophonePause)
    }
}

pub(super) fn supports_stereo_hfp(output_id: AudioObjectId) -> bool {
    get_property::<u32>(output_id, STEREO_HFP_SUPPORTED, GLOBAL).is_ok_and(|supported| supported == 1)
}

fn find_default_headset() -> Result<Option<Headset>, String> {
    let output_id = get_property::<u32>(SYSTEM_OBJECT, DEFAULT_OUTPUT, GLOBAL)?;
    if output_id == 0 || get_property::<u32>(output_id, DEVICE_ALIVE, GLOBAL)? == 0 {
        return Ok(None);
    }
    let transport = get_property::<u32>(output_id, TRANSPORT_TYPE, GLOBAL)?;
    if transport != BLUETOOTH_TRANSPORT && transport != BLUETOOTH_LE_TRANSPORT {
        return Ok(None);
    }
    if stream_count(output_id, OUTPUT)? == 0
        || !supports_stereo_hfp(output_id)
        || get_property::<u32>(output_id, STEREO_HFP_ALLOWED, GLOBAL).unwrap_or(0) != 1
        || !is_settable(output_id, &address(BLUETOOTH_FORMAT, GLOBAL, MAIN))?
    {
        return Ok(None);
    }

    let output_uid = get_cf_string(output_id, DEVICE_UID)?;
    let Some(input_id) = paired_input_device(output_id, &output_uid)? else {
        return Ok(None);
    };

    Ok(Some(Headset {
        output_id,
        input_id,
        uid: output_uid,
    }))
}

fn headset_mic_selected_or_running(
    input_id: AudioObjectId,
    default_input: Option<AudioObjectId>,
    mic_running: bool,
) -> bool {
    default_input == Some(input_id) || mic_running
}

fn paired_input_device(output_id: AudioObjectId, output_uid: &str) -> Result<Option<AudioObjectId>, String> {
    let device_ids = get_array::<AudioObjectId>(SYSTEM_OBJECT, DEVICES, GLOBAL)?;
    let mut related = get_array::<AudioObjectId>(output_id, RELATED_DEVICES, GLOBAL).unwrap_or_default();
    related.push(output_id);

    for candidate in related {
        if device_has_input(candidate)? && is_bluetooth(candidate).unwrap_or(false) {
            return Ok(Some(candidate));
        }
    }

    let Some(base_uid) = output_uid.strip_suffix(":output") else {
        return Ok(None);
    };
    let input_uid = format!("{base_uid}:input");
    for candidate in device_ids {
        if candidate == output_id || !is_bluetooth(candidate).unwrap_or(false) {
            continue;
        }
        if device_has_input(candidate)?
            && get_cf_string(candidate, DEVICE_UID).is_ok_and(|uid| uid == input_uid)
        {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

fn device_has_input(device_id: AudioObjectId) -> Result<bool, String> {
    Ok(get_property::<u32>(device_id, DEVICE_ALIVE, GLOBAL)? != 0 && stream_count(device_id, INPUT)? > 0)
}

fn is_bluetooth(device_id: AudioObjectId) -> Result<bool, String> {
    let transport = get_property::<u32>(device_id, TRANSPORT_TYPE, GLOBAL)?;
    Ok(transport == BLUETOOTH_TRANSPORT || transport == BLUETOOTH_LE_TRANSPORT)
}

fn volume_element_settable(device_id: AudioObjectId, element: Element) -> bool {
    let addr = address(VOLUME_SCALAR, OUTPUT, element);
    has_property(device_id, &addr) && is_settable(device_id, &addr).unwrap_or(false)
}

fn volume_elements(device_id: AudioObjectId) -> Option<&'static [Element]> {
    if volume_element_settable(device_id, MAIN) {
        Some(&[MAIN])
    } else if volume_element_settable(device_id, 1) && volume_element_settable(device_id, 2) {
        Some(&[1, 2])
    } else {
        None
    }
}

fn valid_volume(value: f32) -> Result<f32, String> {
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err("AirPods volume is outside the expected range".to_owned())
    }
}

fn read_writable_volume(device_id: AudioObjectId) -> Result<VolumeSnapshot, String> {
    match volume_elements(device_id) {
        Some([1, 2]) => Ok(VolumeSnapshot::Stereo {
            left: valid_volume(get_property_at(device_id, VOLUME_SCALAR, OUTPUT, 1)?)?,
            right: valid_volume(get_property_at(device_id, VOLUME_SCALAR, OUTPUT, 2)?)?,
        }),
        Some([MAIN]) => Ok(VolumeSnapshot::Main(valid_volume(get_property_at(
            device_id,
            VOLUME_SCALAR,
            OUTPUT,
            MAIN,
        )?)?)),
        _ => Err("AirPods volume is not writable".to_owned()),
    }
}

fn read_writable_audio(device_id: AudioObjectId) -> Result<SavedAudio, String> {
    Ok(SavedAudio {
        volume: read_writable_volume(device_id)?,
        muted: read_output_mute_value(device_id),
    })
}

fn clamp_volume(device_id: AudioObjectId) -> Result<(), String> {
    let Some(elements) = volume_elements(device_id) else {
        return Err("AirPods volume is not writable".to_owned());
    };
    let mut first_error = None;
    for &element in elements {
        let current = match get_property_at::<f32>(device_id, VOLUME_SCALAR, OUTPUT, element) {
            Ok(current) => current,
            Err(error) => {
                first_error.get_or_insert(error);
                continue;
            }
        };
        if let Err(error) = valid_volume(current) {
            first_error.get_or_insert(error);
            continue;
        }
        if current > 0.002
            && let Err(error) = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, element), &0.0f32)
        {
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

fn restore_audio(device_id: AudioObjectId, saved: SavedAudio) -> Result<(), String> {
    match volume_elements(device_id) {
        Some([1, 2]) => {
            let (left, right) = saved.volume.stereo_levels();
            if let Err(error) = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 1), &left) {
                let _ = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 1), &0.0f32);
                let _ = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 2), &0.0f32);
                return Err(error);
            }
            if let Err(error) = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 2), &right) {
                let _ = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 1), &0.0f32);
                let _ = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 2), &0.0f32);
                return Err(error);
            }
        }
        Some([MAIN]) => {
            let main = saved.volume.main_level();
            if let Err(error) = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, MAIN), &main) {
                let _ = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, MAIN), &0.0f32);
                return Err(error);
            }
        }
        _ => return Err("AirPods volume is not writable".to_owned()),
    }
    if let Some(muted) = saved.restored_mute() {
        sync_output_mute_value(device_id, muted)?;
    }
    Ok(())
}

#[derive(Default)]
struct GuardInner {
    started_at: Option<Instant>,
    hfp_generation: u64,
    latest_a2dp: Option<SavedAudio>,
}

struct VolumeGuardState {
    uid: String,
    enabled: AtomicBool,
    inner: Mutex<GuardInner>,
}

impl VolumeGuardState {
    fn hfp_generation(&self) -> u64 {
        self.inner.lock().map(|inner| inner.hfp_generation).unwrap_or(0)
    }

    fn mark_stereo_hfp(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.hfp_generation = inner.hfp_generation.wrapping_add(1);
            inner.started_at.get_or_insert_with(Instant::now);
        }
    }

    fn commit_a2dp_audio(&self, expected_generation: u64, current: SavedAudio) -> bool {
        if let Ok(mut inner) = self.inner.lock() {
            if inner.hfp_generation != expected_generation {
                return false;
            }
            inner.started_at = None;
            inner.latest_a2dp = Some(current);
            true
        } else {
            false
        }
    }

    fn record_a2dp_audio(&self, audio: SavedAudio) {
        if let Ok(mut inner) = self.inner.lock()
            && inner.started_at.is_none()
        {
            inner.latest_a2dp = Some(audio);
        }
    }

    fn take_a2dp_audio(&self) -> Option<SavedAudio> {
        self.inner
            .lock()
            .ok()
            .and_then(|mut inner| inner.latest_a2dp.take())
    }

    fn elapsed(&self) -> Option<Duration> {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| inner.started_at.map(|started_at| started_at.elapsed()))
    }
}

struct ListenerToken {
    _watcher: Watcher,
    state: Arc<VolumeGuardState>,
}

impl ListenerToken {
    fn install(device_id: AudioObjectId, uid: &str) -> Result<Self, String> {
        let state = Arc::new(VolumeGuardState {
            uid: uid.to_owned(),
            enabled: AtomicBool::new(true),
            inner: Mutex::new(GuardInner::default()),
        });
        let callback_state = state.clone();
        let mut addresses = vec![address(CURRENT_PROFILE, GLOBAL, MAIN)];
        for selector in [VOLUME_SCALAR, MUTE] {
            for element in [MAIN, 1, 2] {
                let control_address = address(selector, OUTPUT, element);
                if has_property(device_id, &control_address) {
                    addresses.push(control_address);
                }
            }
        }
        let watcher = watch_properties(device_id, addresses, move || {
            if !callback_state.enabled.load(Ordering::Acquire)
                || matches_uid(device_id, &callback_state.uid).ok() != Some(true)
            {
                return;
            }
            match current_profile(device_id).ok() {
                Some(A2DP_PROFILE) => {
                    if let Ok(audio) = read_writable_audio(device_id)
                        && current_profile(device_id).ok() == Some(A2DP_PROFILE)
                    {
                        callback_state.record_a2dp_audio(audio);
                    }
                }
                Some(STEREO_HFP_PROFILE) => {
                    callback_state.mark_stereo_hfp();
                    if callback_state
                        .elapsed()
                        .is_some_and(|elapsed| elapsed < VOLUME_SETTLE)
                    {
                        let _ = clamp_volume(device_id);
                    }
                }
                _ => {}
            }
        })?;
        Ok(Self {
            _watcher: watcher,
            state,
        })
    }
}

impl Drop for ListenerToken {
    fn drop(&mut self) {
        self.state.enabled.store(false, Ordering::Release);
    }
}

fn is_high_stereo(device_id: AudioObjectId) -> Result<bool, String> {
    Ok(current_profile(device_id)? == STEREO_HFP_PROFILE && is_48khz(nominal_sample_rate(device_id)?))
}

fn is_48khz(rate: f64) -> bool {
    rate.is_finite() && (rate - 48_000.0).abs() <= 0.5
}

fn current_profile(device_id: AudioObjectId) -> Result<u32, String> {
    get_property(device_id, CURRENT_PROFILE, GLOBAL)
}

fn nominal_sample_rate(device_id: AudioObjectId) -> Result<f64, String> {
    get_property(device_id, NOMINAL_SAMPLE_RATE, GLOBAL)
}

fn is_running(device_id: AudioObjectId) -> Result<bool, String> {
    Ok(get_property::<u32>(device_id, DEVICE_RUNNING, GLOBAL)? != 0)
}

fn matches_uid(device_id: AudioObjectId, uid: &str) -> Result<bool, String> {
    match get_cf_string_with_error(device_id, DEVICE_UID) {
        Ok(current) => Ok(current == uid),
        Err(error) if error.is_stale_object() => Ok(false),
        Err(error) => Err(error.message()),
    }
}

fn stream_count(device_id: AudioObjectId, scope: Scope) -> Result<usize, String> {
    Ok(get_array::<u32>(device_id, DEVICE_STREAMS, scope)?.len())
}

fn get_property_at<T: Copy>(
    object_id: AudioObjectId,
    selector: Selector,
    scope: Scope,
    element: Element,
) -> Result<T, String> {
    read_property(object_id, &address(selector, scope, element)).map_err(|error| error.message())
}

fn bluetooth_format_dictionary(format: u32) -> CFRetained<CFDictionary<CFString, CFNumber>> {
    let key = CFString::from_str(FORMAT_DICTIONARY_KEY);
    let value = CFNumber::new_i32(format as i32);
    CFDictionary::from_slices(&[&key], &[&value])
}

fn set_bluetooth_format(device_id: AudioObjectId, format: u32) -> Result<(), String> {
    let dictionary = bluetooth_format_dictionary(format);
    set_property(
        device_id,
        &address(BLUETOOTH_FORMAT, GLOBAL, MAIN),
        &CFRetained::as_ptr(&dictionary).as_ptr(),
    )
    .map_err(|error| format!("Could not set the Bluetooth audio format: {error}"))
}

fn address(selector: Selector, scope: Scope, element: Element) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: element,
    }
}

const fn fourcc(bytes: [u8; 4]) -> u32 {
    u32::from_be_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bluetooth_format_dictionary_preserves_the_requested_format() {
        for format in [A2DP_PROFILE, STEREO_HFP_PROFILE] {
            let dictionary = bluetooth_format_dictionary(format);
            assert_eq!(
                dictionary
                    .get(&CFString::from_str(FORMAT_DICTIONARY_KEY))
                    .unwrap()
                    .as_i32(),
                Some(format as i32)
            );
        }
    }

    #[test]
    fn disabled_needs_no_audio_device() {
        assert_eq!(StereoHfp::new().update(false).unwrap(), Status::Disabled);
    }

    #[test]
    fn distinguishes_high_stereo_from_lower_rates() {
        assert!(is_48khz(48_000.0));
        assert!(!is_48khz(24_000.0));
        assert!(!is_48khz(16_000.0));
        assert!(!is_48khz(f64::NAN));
    }

    #[test]
    fn volume_snapshot_maps_between_stereo_and_main_channels() {
        let stereo = VolumeSnapshot::Stereo {
            left: 0.4,
            right: 0.6,
        };
        assert_eq!(stereo.main_level(), 0.5);
        assert_eq!(stereo.stereo_levels(), (0.4, 0.6));

        let main = VolumeSnapshot::Main(0.25);
        assert_eq!(main.main_level(), 0.25);
        assert_eq!(main.stereo_levels(), (0.25, 0.25));
    }

    #[test]
    fn dropping_an_adopted_lease_leaves_the_active_session_intact() {
        assert!(!should_release_on_drop(false));
        assert!(should_release_on_drop(true));

        let adopted = StereoHfp {
            lease: Some(Lease {
                headset: Headset {
                    output_id: 0,
                    input_id: 0,
                    uid: "adopted".to_owned(),
                },
                volume: SavedAudio {
                    volume: VolumeSnapshot::Main(0.5),
                    muted: Some(false),
                },
                guard: None,
                high_rate_since: None,
                active: true,
                settled: true,
                owned: false,
                release_volume: None,
            }),
        };
        drop(adopted);
    }

    #[test]
    fn guard_state_tracks_latest_a2dp_volume_and_mute_state() {
        let state = VolumeGuardState {
            uid: "airpods".to_owned(),
            enabled: AtomicBool::new(true),
            inner: Mutex::new(GuardInner::default()),
        };
        let initial = SavedAudio {
            volume: VolumeSnapshot::Main(0.4),
            muted: Some(false),
        };
        let lowered = SavedAudio {
            volume: VolumeSnapshot::Main(0.0),
            muted: Some(true),
        };
        let gen0 = state.hfp_generation();
        assert!(state.commit_a2dp_audio(gen0, initial));
        state.record_a2dp_audio(lowered);
        state.mark_stereo_hfp();
        assert!(!state.commit_a2dp_audio(
            gen0,
            SavedAudio {
                volume: VolumeSnapshot::Main(0.0),
                muted: Some(false),
            }
        ));
        assert_eq!(state.take_a2dp_audio(), Some(lowered));
        assert_eq!(state.take_a2dp_audio(), None);
        let gen1 = state.hfp_generation();
        assert!(state.commit_a2dp_audio(gen1, initial));
        assert!(state.elapsed().is_none());

        assert_eq!(lowered.restored_mute(), Some(true));
        assert_eq!(
            SavedAudio {
                volume: VolumeSnapshot::Main(0.0),
                muted: Some(false),
            }
            .restored_mute(),
            Some(true)
        );
        assert_eq!(
            SavedAudio {
                volume: VolumeSnapshot::Main(0.5),
                muted: Some(true),
            }
            .restored_mute(),
            Some(true)
        );
        assert_eq!(initial.restored_mute(), Some(false));
    }

    #[test]
    fn stereo_hfp_only_targets_headset_when_its_mic_is_default_or_running() {
        assert!(!headset_mic_selected_or_running(138, Some(99), false));
        assert!(!headset_mic_selected_or_running(138, None, false));
        assert!(headset_mic_selected_or_running(138, Some(138), false));
        assert!(headset_mic_selected_or_running(138, Some(99), true));
    }
}
