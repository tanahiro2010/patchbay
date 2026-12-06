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

use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

use super::{
    AudioObjectId, AudioObjectPropertyAddress, AudioObjectPropertyElement as Element,
    AudioObjectPropertyScope as Scope, AudioObjectPropertySelector as Selector, CFRelease, CfIndex,
    CfStringRef, ELEMENT_MAIN as MAIN, PROPERTY_DEFAULT_OUTPUT as DEFAULT_OUTPUT,
    PROPERTY_DEVICES as DEVICES, PROPERTY_STREAMS as DEVICE_STREAMS, PROPERTY_UID as DEVICE_UID,
    PROPERTY_VOLUME_SCALAR as VOLUME_SCALAR, SCOPE_GLOBAL as GLOBAL, SCOPE_INPUT as INPUT,
    SCOPE_OUTPUT as OUTPUT, SYSTEM_OBJECT, UTF8_ENCODING, Watcher, get_array, get_cf_string,
    get_cf_string_with_error, get_property, property_is_settable as is_settable, read_property,
    set_property_value as set_property, watch_properties,
};

type CfNumberRef = *const c_void;
type CfDictionaryRef = *const c_void;

const CF_NUMBER_SINT32: CfIndex = 3;

const TRANSPORT_TYPE: Selector = fourcc(*b"tran");
const RELATED_DEVICES: Selector = fourcc(*b"akin");
const DEVICE_ALIVE: Selector = fourcc(*b"livn");
const DEVICE_RUNNING: Selector = fourcc(*b"gone");
const NOMINAL_SAMPLE_RATE: Selector = fourcc(*b"nsrt");

const STEREO_HFP_SUPPORTED: Selector = fourcc(*b"shsp");
const STEREO_HFP_ALLOWED: Selector = fourcc(*b"shal");
const BLUETOOTH_FORMAT: Selector = fourcc(*b"btfo");
const CURRENT_PROFILE: Selector = fourcc(*b"avcp");
const A2DP_PROFILE: u32 = fourcc(*b"tacl");
const STEREO_HFP_PROFILE: u32 = fourcc(*b"tsco");
const BLUETOOTH_TRANSPORT: u32 = fourcc(*b"blue");
const BLUETOOTH_LE_TRANSPORT: u32 = fourcc(*b"blea");
const FORMAT_DICTIONARY_KEY: &[u8] = b"kBluetoothAudioDevicePropertyFormat\0";

const VOLUME_SETTLE: Duration = Duration::from_millis(1_200);
const ROUTE_SETTLE_TIMEOUT: Duration = Duration::from_millis(1_500);
const ROUTE_POLL_INTERVAL: Duration = Duration::from_millis(20);

type DictionaryRetain = Option<unsafe extern "C" fn(*const c_void, *const c_void) -> *const c_void>;
type DictionaryRelease = Option<unsafe extern "C" fn(*const c_void, *const c_void)>;
type DictionaryDescription = Option<unsafe extern "C" fn(*const c_void) -> CfStringRef>;
type DictionaryEqual = Option<unsafe extern "C" fn(*const c_void, *const c_void) -> u8>;
type DictionaryHash = Option<unsafe extern "C" fn(*const c_void) -> usize>;

#[repr(C)]
struct DictionaryKeyCallbacks {
    version: CfIndex,
    retain: DictionaryRetain,
    release: DictionaryRelease,
    copy_description: DictionaryDescription,
    equal: DictionaryEqual,
    hash: DictionaryHash,
}

#[repr(C)]
struct DictionaryValueCallbacks {
    version: CfIndex,
    retain: DictionaryRetain,
    release: DictionaryRelease,
    copy_description: DictionaryDescription,
    equal: DictionaryEqual,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(
        allocator: *const c_void,
        string: *const c_char,
        encoding: u32,
    ) -> CfStringRef;
    fn CFNumberCreate(
        allocator: *const c_void,
        number_type: CfIndex,
        value: *const c_void,
    ) -> CfNumberRef;
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        count: CfIndex,
        key_callbacks: *const DictionaryKeyCallbacks,
        value_callbacks: *const DictionaryValueCallbacks,
    ) -> CfDictionaryRef;

    static kCFTypeDictionaryKeyCallBacks: DictionaryKeyCallbacks;
    static kCFTypeDictionaryValueCallBacks: DictionaryValueCallbacks;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Disabled,
    Unavailable,
    WaitingForPlaybackPause,
    WaitingForMicrophonePause,
    Armed,
    Stabilizing,
    Active,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Disabled",
            Self::Unavailable => "Connected output does not offer Stereo HFP",
            Self::WaitingForPlaybackPause => "Waiting for playback pause",
            Self::WaitingForMicrophonePause => "Waiting for microphone to pause",
            Self::Armed => "Waiting for AirPods microphone",
            Self::Stabilizing => "Stabilising AirPods audio",
            Self::Active => "48 kHz Stereo HFP",
        }
    }
}

#[derive(Clone, Debug)]
struct Headset {
    output_id: AudioObjectId,
    input_id: AudioObjectId,
    uid: String,
}

#[derive(Clone, Copy, Debug)]
struct StereoVolume {
    left: f32,
    right: f32,
}

struct Lease {
    headset: Headset,
    volume: StereoVolume,
    guard: Option<ListenerToken>,
    high_rate_since: Option<Instant>,
    active: bool,
    settled: bool,
    release_volume: Option<StereoVolume>,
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
            let released = release_lease(self.lease.as_mut().unwrap(), true)?;
            if !released {
                return waiting_for_idle(&self.lease.as_ref().unwrap().headset);
            }
            self.lease = None;
        }

        let Some(candidate) = candidate else {
            return Ok(Status::Unavailable);
        };

        if let Some(lease) = self.lease.as_mut() {
            return update_lease(lease);
        }

        match current_profile(candidate.output_id)? {
            STEREO_HFP_PROFILE => {
                if is_high_stereo(candidate.output_id)? {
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

        let volume = read_writable_stereo_volume(candidate.output_id)?;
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
        if let Some(mut lease) = self.lease.take() {
            let _ = release_lease(&mut lease, false);
        }
    }
}

fn update_lease(lease: &mut Lease) -> Result<Status, String> {
    if !matches_uid(lease.headset.output_id, &lease.headset.uid)? {
        lease.guard.take();
        return Ok(Status::Unavailable);
    }

    match current_profile(lease.headset.output_id)? {
        A2DP_PROFILE => {
            if lease.active {
                lease.active = false;
                lease.settled = false;
                lease.high_rate_since = None;
                lease.volume = read_writable_stereo_volume(lease.headset.output_id)?;
            } else if lease.settled {
                lease.settled = false;
                lease.high_rate_since = None;
                lease.volume = read_writable_stereo_volume(lease.headset.output_id)?;
            }
            if lease.guard.is_none() {
                lease.guard = Some(ListenerToken::install(
                    lease.headset.output_id,
                    &lease.headset.uid,
                )?);
            }
            if let Some(guard) = &lease.guard {
                guard.state.reset();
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
                guard.state.mark_stereo_hfp();
                clamp_stereo_volume(lease.headset.output_id)?;
            }

            if is_48khz(rate) {
                let started = lease.high_rate_since.get_or_insert_with(Instant::now);
                if started.elapsed() < VOLUME_SETTLE {
                    return Ok(Status::Stabilizing);
                }
                if let Some(guard) = lease.guard.take() {
                    guard.state.enabled.store(false, Ordering::Release);
                    drop(guard);
                }
                restore_stereo_volume(lease.headset.output_id, lease.volume)?;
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
                    guard.state.enabled.store(false, Ordering::Release);
                    drop(lease.guard.take());
                    restore_stereo_volume(lease.headset.output_id, lease.volume)?;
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
                read_writable_stereo_volume(lease.headset.output_id)?
            } else {
                lease.volume
            });
        }
        clamp_stereo_volume(lease.headset.output_id)?;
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
        restore_stereo_volume(lease.headset.output_id, volume)?;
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
    get_property::<u32>(output_id, STEREO_HFP_SUPPORTED, GLOBAL)
        .is_ok_and(|supported| supported == 1)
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

fn paired_input_device(
    output_id: AudioObjectId,
    output_uid: &str,
) -> Result<Option<AudioObjectId>, String> {
    let device_ids = get_array::<AudioObjectId>(SYSTEM_OBJECT, DEVICES, GLOBAL)?;
    let mut related =
        get_array::<AudioObjectId>(output_id, RELATED_DEVICES, GLOBAL).unwrap_or_default();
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
    Ok(get_property::<u32>(device_id, DEVICE_ALIVE, GLOBAL)? != 0
        && stream_count(device_id, INPUT)? > 0)
}

fn is_bluetooth(device_id: AudioObjectId) -> Result<bool, String> {
    let transport = get_property::<u32>(device_id, TRANSPORT_TYPE, GLOBAL)?;
    Ok(transport == BLUETOOTH_TRANSPORT || transport == BLUETOOTH_LE_TRANSPORT)
}

fn read_writable_stereo_volume(device_id: AudioObjectId) -> Result<StereoVolume, String> {
    let left_address = address(VOLUME_SCALAR, OUTPUT, 1);
    let right_address = address(VOLUME_SCALAR, OUTPUT, 2);
    if !is_settable(device_id, &left_address)? || !is_settable(device_id, &right_address)? {
        return Err("AirPods stereo volume is not writable on both channels".to_owned());
    }
    let volume = StereoVolume {
        left: get_property_at(device_id, VOLUME_SCALAR, OUTPUT, 1)?,
        right: get_property_at(device_id, VOLUME_SCALAR, OUTPUT, 2)?,
    };
    if !volume.left.is_finite()
        || !volume.right.is_finite()
        || !(0.0..=1.0).contains(&volume.left)
        || !(0.0..=1.0).contains(&volume.right)
    {
        return Err("AirPods stereo volume is outside the expected range".to_owned());
    }
    Ok(volume)
}

fn clamp_stereo_volume(device_id: AudioObjectId) -> Result<(), String> {
    let mut first_error = None;
    for element in [1, 2] {
        let current = match get_property_at::<f32>(device_id, VOLUME_SCALAR, OUTPUT, element) {
            Ok(current) => current,
            Err(error) => {
                first_error.get_or_insert(error);
                continue;
            }
        };
        if !current.is_finite() || !(0.0..=1.0).contains(&current) {
            first_error.get_or_insert_with(|| {
                "AirPods stereo volume is outside the expected range".to_owned()
            });
            continue;
        }
        if current > 0.002
            && let Err(error) =
                set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, element), &0.0f32)
        {
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

fn restore_stereo_volume(device_id: AudioObjectId, volume: StereoVolume) -> Result<(), String> {
    if let Err(error) = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 1), &volume.left) {
        let _ = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 1), &0.0f32);
        let _ = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 2), &0.0f32);
        return Err(error);
    }
    if let Err(error) = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 2), &volume.right) {
        let _ = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 1), &0.0f32);
        let _ = set_property(device_id, &address(VOLUME_SCALAR, OUTPUT, 2), &0.0f32);
        return Err(error);
    }
    Ok(())
}

struct VolumeGuardState {
    uid: String,
    enabled: AtomicBool,
    started_at: Mutex<Option<Instant>>,
}

impl VolumeGuardState {
    fn mark_stereo_hfp(&self) {
        if let Ok(mut started_at) = self.started_at.lock() {
            started_at.get_or_insert_with(Instant::now);
        }
    }

    fn reset(&self) {
        if let Ok(mut started_at) = self.started_at.lock() {
            *started_at = None;
        }
    }

    fn elapsed(&self) -> Option<Duration> {
        self.started_at
            .lock()
            .ok()
            .and_then(|started_at| started_at.map(|started_at| started_at.elapsed()))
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
            started_at: Mutex::new(None),
        });
        let callback_state = state.clone();
        let addresses = [
            address(CURRENT_PROFILE, GLOBAL, MAIN),
            address(VOLUME_SCALAR, OUTPUT, 1),
            address(VOLUME_SCALAR, OUTPUT, 2),
        ];
        let watcher = watch_properties(device_id, addresses, move || {
            if !callback_state.enabled.load(Ordering::Acquire)
                || matches_uid(device_id, &callback_state.uid).ok() != Some(true)
                || current_profile(device_id).ok() != Some(STEREO_HFP_PROFILE)
            {
                return;
            }
            callback_state.mark_stereo_hfp();
            if callback_state
                .elapsed()
                .is_some_and(|elapsed| elapsed < VOLUME_SETTLE)
            {
                let _ = clamp_stereo_volume(device_id);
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
    Ok(current_profile(device_id)? == STEREO_HFP_PROFILE
        && is_48khz(nominal_sample_rate(device_id)?))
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

fn set_bluetooth_format(device_id: AudioObjectId, format: u32) -> Result<(), String> {
    let key = unsafe {
        CFStringCreateWithCString(
            ptr::null(),
            FORMAT_DICTIONARY_KEY.as_ptr().cast(),
            UTF8_ENCODING,
        )
    };
    if key.is_null() {
        return Err("Could not create the Bluetooth format property key".to_owned());
    }
    let number = unsafe {
        CFNumberCreate(
            ptr::null(),
            CF_NUMBER_SINT32,
            &format as *const u32 as *const c_void,
        )
    };
    if number.is_null() {
        unsafe { CFRelease(key) };
        return Err("Could not create the Bluetooth format value".to_owned());
    }
    let keys = [key];
    let values = [number];
    let dictionary = unsafe {
        CFDictionaryCreate(
            ptr::null(),
            keys.as_ptr().cast(),
            values.as_ptr().cast(),
            1,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        )
    };
    unsafe {
        CFRelease(key);
        CFRelease(number);
    }
    if dictionary.is_null() {
        return Err("Could not create the Bluetooth format request".to_owned());
    }

    let result = set_property(
        device_id,
        &address(BLUETOOTH_FORMAT, GLOBAL, MAIN),
        &dictionary,
    );
    unsafe { CFRelease(dictionary) };
    result.map_err(|error| format!("Could not set the Bluetooth audio format: {error}"))
}

fn address(selector: Selector, scope: Scope, element: Element) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        selector,
        scope,
        element,
    }
}

const fn fourcc(bytes: [u8; 4]) -> u32 {
    u32::from_be_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
