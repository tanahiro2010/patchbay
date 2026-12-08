use objc2_core_foundation::{CFRetained, CFString};
use patchbay_callback::{self as callback, Unregister};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{self, NonNull};

pub mod airpods;
mod bluetooth;

pub use bluetooth::{disconnect, paired_devices, reconnect};
use patchbay_types::{ActiveRoute, Control, Controls, Device, Direction, address_from_audio_uid};

use objc2_audio_toolbox::kAudioHardwareServiceDeviceProperty_VirtualMainVolume as PROPERTY_VIRTUAL_MAIN_VOLUME;
use objc2_core_audio::{
    AudioObjectAddPropertyListener, AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize,
    AudioObjectHasProperty, AudioObjectID as AudioObjectId, AudioObjectIsPropertySettable,
    AudioObjectPropertyAddress, AudioObjectPropertyElement, AudioObjectPropertyScope,
    AudioObjectPropertySelector, AudioObjectRemovePropertyListener, AudioObjectSetPropertyData,
    kAudioDevicePropertyDeviceCanBeDefaultDevice as PROPERTY_CAN_BE_DEFAULT,
    kAudioDevicePropertyDeviceIsAlive as PROPERTY_IS_ALIVE, kAudioDevicePropertyDeviceUID as PROPERTY_UID,
    kAudioDevicePropertyMute as PROPERTY_MUTE, kAudioDevicePropertyStreams as PROPERTY_STREAMS,
    kAudioDevicePropertyTransportType as PROPERTY_TRANSPORT,
    kAudioDevicePropertyVolumeScalar as PROPERTY_VOLUME_SCALAR,
    kAudioDeviceTransportTypeBluetooth as TRANSPORT_BLUETOOTH,
    kAudioDeviceTransportTypeBluetoothLE as TRANSPORT_BLUETOOTH_LE,
    kAudioDeviceTransportTypeBuiltIn as TRANSPORT_BUILT_IN,
    kAudioHardwareBadObjectError as BAD_OBJECT_STATUS,
    kAudioHardwarePropertyDefaultInputDevice as PROPERTY_DEFAULT_INPUT,
    kAudioHardwarePropertyDefaultOutputDevice as PROPERTY_DEFAULT_OUTPUT,
    kAudioHardwarePropertyDevices as PROPERTY_DEVICES,
    kAudioHardwarePropertyProcessObjectList as PROPERTY_PROCESS_OBJECTS,
    kAudioObjectPropertyElementMain as ELEMENT_MAIN, kAudioObjectPropertyName as PROPERTY_NAME,
    kAudioObjectPropertyScopeGlobal as SCOPE_GLOBAL, kAudioObjectPropertyScopeInput as SCOPE_INPUT,
    kAudioObjectPropertyScopeOutput as SCOPE_OUTPUT, kAudioObjectSystemObject,
    kAudioProcessPropertyDevices as PROPERTY_PROCESS_DEVICES,
    kAudioProcessPropertyIsRunningInput as PROPERTY_PROCESS_RUNNING_INPUT,
    kAudioProcessPropertyIsRunningOutput as PROPERTY_PROCESS_RUNNING_OUTPUT,
};
type OsStatus = i32;
const SYSTEM_OBJECT: AudioObjectId = kAudioObjectSystemObject as AudioObjectId;
const PROPERTY_ADDRESSES: [AudioObjectPropertyAddress; 3] = [
    AudioObjectPropertyAddress {
        mSelector: PROPERTY_DEVICES,
        mScope: SCOPE_GLOBAL,
        mElement: ELEMENT_MAIN,
    },
    AudioObjectPropertyAddress {
        mSelector: PROPERTY_DEFAULT_OUTPUT,
        mScope: SCOPE_GLOBAL,
        mElement: ELEMENT_MAIN,
    },
    AudioObjectPropertyAddress {
        mSelector: PROPERTY_DEFAULT_INPUT,
        mScope: SCOPE_GLOBAL,
        mElement: ELEMENT_MAIN,
    },
];
trait CoreAudioDirection {
    fn scope(self) -> AudioObjectPropertyScope;
    fn default_property(self) -> AudioObjectPropertySelector;
}

impl CoreAudioDirection for Direction {
    fn scope(self) -> AudioObjectPropertyScope {
        match self {
            Self::Output => SCOPE_OUTPUT,
            Self::Input => SCOPE_INPUT,
        }
    }

    fn default_property(self) -> AudioObjectPropertySelector {
        match self {
            Self::Output => PROPERTY_DEFAULT_OUTPUT,
            Self::Input => PROPERTY_DEFAULT_INPUT,
        }
    }
}

#[derive(Debug)]
enum PropertyError {
    Status(OsStatus),
    InvalidData(&'static str),
}

impl PropertyError {
    fn message(&self) -> String {
        match self {
            Self::Status(status) => format!("CoreAudio returned status {status}"),
            Self::InvalidData(message) => (*message).to_owned(),
        }
    }

    fn is_stale_object(&self) -> bool {
        matches!(self, Self::Status(BAD_OBJECT_STATUS))
    }
}

type WatchCallback = Box<dyn Fn() + Send + Sync>;

pub struct Watcher {
    _registration: callback::Registration<WatchCallback, AudioListeners>,
}

struct AudioListeners {
    object_id: AudioObjectId,
    addresses: Vec<AudioObjectPropertyAddress>,
}

impl Unregister for AudioListeners {
    fn unregister(self, info: *mut c_void) {
        for address in &self.addresses {
            unsafe {
                AudioObjectRemovePropertyListener(
                    self.object_id,
                    address.into(),
                    Some(audio_property_changed),
                    info,
                );
            }
        }
    }
}

pub fn watch(on_change: impl Fn() + Send + Sync + 'static) -> Result<Watcher, String> {
    watch_properties(SYSTEM_OBJECT, PROPERTY_ADDRESSES, on_change)
}

pub fn watch_controls(
    device: &Device,
    available: Controls,
    on_change: impl Fn() + Send + Sync + 'static,
) -> Result<Watcher, String> {
    let scope = device.direction.scope();
    let mut addresses = Vec::new();
    if available.volume.value().is_some() {
        addresses.extend(writable_volume_addresses(device.id, scope));
    }
    if available.muted.value().is_some() {
        for element in writable_mute_elements(device.id, scope) {
            addresses.push(AudioObjectPropertyAddress {
                mSelector: PROPERTY_MUTE,
                mScope: scope,
                mElement: element,
            });
        }
    }
    watch_properties(device.id, addresses, on_change)
}

fn watch_properties(
    object_id: AudioObjectId,
    addresses: impl IntoIterator<Item = AudioObjectPropertyAddress>,
    on_change: impl Fn() + Send + Sync + 'static,
) -> Result<Watcher, String> {
    let callback: WatchCallback = Box::new(on_change);
    let registration = callback::register(callback, |info| {
        let mut listeners = AudioListeners {
            object_id,
            addresses: Vec::new(),
        };
        for address in addresses {
            let status = unsafe {
                AudioObjectAddPropertyListener(
                    object_id,
                    (&address).into(),
                    Some(audio_property_changed),
                    info,
                )
            };
            if status != 0 {
                listeners.unregister(info);
                return Err(format!(
                    "Could not watch audio device changes: CoreAudio returned status {status}"
                ));
            }
            listeners.addresses.push(address);
        }
        Ok(listeners)
    })?;
    Ok(Watcher {
        _registration: registration,
    })
}

pub fn devices() -> Result<Vec<Device>, String> {
    let device_ids = get_array::<AudioObjectId>(SYSTEM_OBJECT, PROPERTY_DEVICES, SCOPE_GLOBAL)?;

    let mut devices = Vec::new();
    for id in device_ids {
        if !device_is_alive(id) {
            continue;
        }
        let (Ok(name), Ok(uid)) = (get_cf_string(id, PROPERTY_NAME), get_cf_string(id, PROPERTY_UID)) else {
            continue;
        };
        let transport = get_property::<u32>(id, PROPERTY_TRANSPORT, SCOPE_GLOBAL).ok();
        let bluetooth = matches!(transport, Some(TRANSPORT_BLUETOOTH | TRANSPORT_BLUETOOTH_LE))
            || address_from_audio_uid(&uid).is_some();
        for direction in [Direction::Output, Direction::Input] {
            if !has_streams(id, direction.scope()) {
                continue;
            }

            devices.push(Device {
                id,
                uid: uid.clone(),
                name: name.clone(),
                direction,
                active: false,
                available: true,
                can_be_default: can_be_default(id, direction.scope()),
                bluetooth,
                built_in: transport == Some(TRANSPORT_BUILT_IN),
                supports_stereo_hfp: direction == Direction::Output && airpods::supports_stereo_hfp(id),
            });
        }
    }
    devices.retain(|device| device_is_alive(device.id));
    for direction in [Direction::Input, Direction::Output] {
        if let Ok(id) = default_device_id(direction) {
            for device in devices.iter_mut().filter(|device| device.direction == direction) {
                device.active = device.id == id;
            }
        }
    }

    Ok(devices)
}

pub fn default_device_id(direction: Direction) -> Result<u32, String> {
    get_property(SYSTEM_OBJECT, direction.default_property(), SCOPE_GLOBAL)
}

pub fn active_routes(input: bool, output: bool) -> Result<Vec<ActiveRoute>, String> {
    if !input && !output {
        return Ok(Vec::new());
    }

    let process_ids = get_array::<AudioObjectId>(SYSTEM_OBJECT, PROPERTY_PROCESS_OBJECTS, SCOPE_GLOBAL)?;
    let mut routes = HashMap::new();

    for process_id in process_ids {
        let mut process_routes = Vec::new();
        let mut stale_process = false;

        for (enabled, direction, running_property) in [
            (input, Direction::Input, PROPERTY_PROCESS_RUNNING_INPUT),
            (output, Direction::Output, PROPERTY_PROCESS_RUNNING_OUTPUT),
        ] {
            if !enabled {
                continue;
            }

            let running = match get_property_with_error::<u32>(process_id, running_property, SCOPE_GLOBAL) {
                Ok(running) => running != 0,
                Err(error) if error.is_stale_object() => {
                    stale_process = true;
                    break;
                }
                Err(error) => return Err(error.message()),
            };
            if !running {
                continue;
            }

            let device_ids = match get_array_with_error::<AudioObjectId>(
                process_id,
                PROPERTY_PROCESS_DEVICES,
                direction.scope(),
            ) {
                Ok(device_ids) => device_ids,
                Err(error) if error.is_stale_object() => {
                    stale_process = true;
                    break;
                }
                Err(error) => return Err(error.message()),
            };

            for device_id in device_ids {
                let name = match get_cf_string_with_error(device_id, PROPERTY_NAME) {
                    Ok(name) => name,
                    Err(error) if error.is_stale_object() => continue,
                    Err(error) => return Err(error.message()),
                };
                process_routes.push(ActiveRoute {
                    id: device_id,
                    name,
                    direction,
                });
            }
        }

        if !stale_process {
            for route in process_routes {
                routes.entry((route.id, route.direction)).or_insert(route.name);
            }
        }
    }

    let mut routes = routes
        .into_iter()
        .map(|((id, direction), name)| ActiveRoute { id, name, direction })
        .collect::<Vec<_>>();
    routes.sort_by(|left, right| {
        let direction_order = |direction| match direction {
            Direction::Input => 0,
            Direction::Output => 1,
        };
        direction_order(left.direction)
            .cmp(&direction_order(right.direction))
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(routes)
}

pub fn native_controls(device: &Device) -> Controls {
    if !device_is_current(device) {
        return Controls::default();
    }

    let scope = device.direction.scope();
    let volume_addresses = writable_volume_addresses(device.id, scope);
    let volume = (!volume_addresses.is_empty())
        .then(|| {
            volume_addresses
                .into_iter()
                .map(|address| {
                    read_property::<f32>(device.id, &address)
                        .ok()
                        .filter(|volume| volume.is_finite() && (0.0..=1.0).contains(volume))
                })
                .collect::<Option<Vec<f32>>>()
                .and_then(|values| average_volume(&values))
        })
        .flatten();

    let mute_elements = writable_mute_elements(device.id, scope);
    let muted = (!mute_elements.is_empty())
        .then(|| {
            mute_elements
                .into_iter()
                .map(|element| {
                    read_property::<u32>(
                        device.id,
                        &AudioObjectPropertyAddress {
                            mSelector: PROPERTY_MUTE,
                            mScope: scope,
                            mElement: element,
                        },
                    )
                    .ok()
                    .map(|muted| muted != 0)
                })
                .collect::<Option<Vec<bool>>>()
                .map(|values| values.into_iter().all(|muted| muted))
        })
        .flatten();

    Controls {
        volume: volume.map_or(Control::Unavailable, Control::Known),
        muted: muted.map_or(Control::Unavailable, Control::Known),
    }
}

pub fn macos_controls_volume(device: &Device) -> bool {
    if device.direction != Direction::Output || !device_is_current(device) {
        return true;
    }
    let address = property_address(PROPERTY_VIRTUAL_MAIN_VOLUME, SCOPE_OUTPUT);
    #[allow(deprecated)]
    let virtual_main = probe_property_access(
        unsafe { objc2_audio_toolbox::AudioHardwareServiceHasProperty(device.id, &address) },
        |settable| unsafe {
            objc2_audio_toolbox::AudioHardwareServiceIsPropertySettable(device.id, &address, settable)
        },
    );
    volume_owned_by_macos(virtual_main, |element| {
        output_property_access(device.id, PROPERTY_VOLUME_SCALAR, element)
    })
}

#[derive(Clone, Copy)]
enum PropertyAccess {
    Absent,
    ReadOnly,
    Settable,
    QueryFailed,
}

impl PropertyAccess {
    fn owned_by_macos(self) -> bool {
        matches!(self, Self::Settable | Self::QueryFailed)
    }
}

fn volume_owned_by_macos(
    virtual_main: PropertyAccess,
    element_access: impl Fn(u32) -> PropertyAccess,
) -> bool {
    virtual_main.owned_by_macos() || (0..=2).any(|element| element_access(element).owned_by_macos())
}

#[cfg(test)]
#[test]
fn volume_ownership_checks_virtual_main_and_all_output_elements() {
    use PropertyAccess::{Absent, QueryFailed, ReadOnly, Settable};

    for access in [Absent, ReadOnly] {
        assert!(!volume_owned_by_macos(access, |_| Absent));
        assert!(!volume_owned_by_macos(access, |_| ReadOnly));
    }
    for access in [Settable, QueryFailed] {
        assert!(volume_owned_by_macos(access, |_| Absent));
        for matching_element in 0..=2 {
            assert!(volume_owned_by_macos(Absent, |element| {
                if element == matching_element {
                    access
                } else {
                    Absent
                }
            }));
        }
    }
}

pub fn macos_controls_mute(device: &Device) -> bool {
    !device_is_current(device)
        || (0..=1).any(|element| output_property_access(device.id, PROPERTY_MUTE, element).owned_by_macos())
}

fn output_property_access(id: u32, selector: u32, element: u32) -> PropertyAccess {
    let address = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: SCOPE_OUTPUT,
        mElement: element,
    };
    probe_property_access(
        unsafe { AudioObjectHasProperty(id, (&address).into()) },
        |settable| unsafe { AudioObjectIsPropertySettable(id, (&address).into(), settable.into()) },
    )
}

fn probe_property_access(has_property: bool, query_settable: impl FnOnce(&mut u8) -> i32) -> PropertyAccess {
    if !has_property {
        return PropertyAccess::Absent;
    }
    let mut is_settable = 0;
    match query_settable(&mut is_settable) {
        0 if is_settable != 0 => PropertyAccess::Settable,
        0 => PropertyAccess::ReadOnly,
        _ => PropertyAccess::QueryFailed,
    }
}

const ZERO_VOLUME_THRESHOLD: f32 = 0.005;

pub fn set_volume(
    device: &Device,
    value: f32,
    fallback: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err("Volume must be between 0 and 1".to_owned());
    }
    let value = normalize_volume(device.direction, value);
    ensure_current_device(device)?;

    let scope = device.direction.scope();
    let addresses = writable_volume_addresses(device.id, scope);
    if !addresses.is_empty() {
        let mut written = Vec::with_capacity(addresses.len());
        for address in addresses {
            let previous = read_property::<f32>(device.id, &address).ok();
            if let Err(error) = set_property_value(device.id, &address, &value) {
                for (prev_address, prev_value) in written.into_iter().rev() {
                    if let Some(prev_value) = prev_value {
                        let _ = set_property_value(device.id, &prev_address, &prev_value);
                    }
                }
                return Err(error);
            }
            written.push((address, previous));
        }
        return sync_output_mute(device, value);
    }
    if device.direction == Direction::Output {
        fallback()
    } else {
        Err(format!("{} volume control cannot be changed", device.name))
    }
}

pub fn normalize_volume(direction: Direction, value: f32) -> f32 {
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

fn average_volume(values: &[f32]) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    Some((values.iter().copied().sum::<f32>() / values.len() as f32).clamp(0.0, 1.0))
}

fn writable_volume_addresses(
    device_id: AudioObjectId,
    scope: AudioObjectPropertyScope,
) -> Vec<AudioObjectPropertyAddress> {
    if scope == SCOPE_OUTPUT {
        let virtual_main = property_address(PROPERTY_VIRTUAL_MAIN_VOLUME, scope);
        if has_property(device_id, &virtual_main)
            && property_is_settable(device_id, &virtual_main) == Ok(true)
        {
            return vec![virtual_main];
        }
    }
    let main = property_address(PROPERTY_VOLUME_SCALAR, scope);
    if has_property(device_id, &main) && property_is_settable(device_id, &main) == Ok(true) {
        return vec![main];
    }
    if scope != SCOPE_OUTPUT {
        return Vec::new();
    }
    [1, 2]
        .into_iter()
        .map(|element| AudioObjectPropertyAddress {
            mSelector: PROPERTY_VOLUME_SCALAR,
            mScope: scope,
            mElement: element,
        })
        .filter(|address| {
            has_property(device_id, address) && property_is_settable(device_id, address) == Ok(true)
        })
        .collect()
}

fn target_output_mute(direction: Direction, value: f32) -> Option<bool> {
    (direction == Direction::Output).then_some(value < ZERO_VOLUME_THRESHOLD)
}

fn should_update_mute(current: Option<bool>, target: bool) -> bool {
    current != Some(target)
}

fn mute_target_elements(main_settable: bool) -> &'static [AudioObjectPropertyElement] {
    if main_settable { &[ELEMENT_MAIN] } else { &[1, 2] }
}

fn writable_mute_elements(
    device_id: AudioObjectId,
    scope: AudioObjectPropertyScope,
) -> Vec<AudioObjectPropertyElement> {
    let main = property_address(PROPERTY_MUTE, scope);
    let main_settable = has_property(device_id, &main) && property_is_settable(device_id, &main) == Ok(true);
    if main_settable {
        return vec![ELEMENT_MAIN];
    }
    if scope != SCOPE_OUTPUT {
        return Vec::new();
    }
    mute_target_elements(false)
        .iter()
        .copied()
        .filter(|&element| {
            let address = AudioObjectPropertyAddress {
                mSelector: PROPERTY_MUTE,
                mScope: scope,
                mElement: element,
            };
            has_property(device_id, &address) && property_is_settable(device_id, &address) == Ok(true)
        })
        .collect()
}

pub(crate) fn read_output_mute_value(device_id: AudioObjectId) -> Option<bool> {
    let elements = writable_mute_elements(device_id, SCOPE_OUTPUT);
    if elements.is_empty() {
        return None;
    }
    elements
        .into_iter()
        .map(|element| {
            read_property::<u32>(
                device_id,
                &AudioObjectPropertyAddress {
                    mSelector: PROPERTY_MUTE,
                    mScope: SCOPE_OUTPUT,
                    mElement: element,
                },
            )
            .ok()
            .map(|muted| muted != 0)
        })
        .collect::<Option<Vec<bool>>>()
        .map(|values| values.into_iter().all(|muted| muted))
}

pub(crate) fn sync_output_mute_value(device_id: AudioObjectId, target: bool) -> Result<bool, String> {
    let elements = writable_mute_elements(device_id, SCOPE_OUTPUT);
    if elements.is_empty() {
        return Ok(false);
    }
    for element in elements {
        let address = AudioObjectPropertyAddress {
            mSelector: PROPERTY_MUTE,
            mScope: SCOPE_OUTPUT,
            mElement: element,
        };
        let current = read_property::<u32>(device_id, &address)
            .ok()
            .map(|muted| muted != 0);
        if should_update_mute(current, target) {
            let muted = u32::from(target);
            set_property_value(device_id, &address, &muted)?;
        }
    }
    Ok(true)
}

pub fn sync_native_output_mute(device: &Device, value: f32) -> Result<bool, String> {
    let Some(target) = target_output_mute(device.direction, value) else {
        return Ok(false);
    };
    ensure_current_device(device)?;
    sync_output_mute_value(device.id, target)
}

fn sync_output_mute(device: &Device, value: f32) -> Result<(), String> {
    let Some(target) = target_output_mute(device.direction, value) else {
        return Ok(());
    };
    sync_output_mute_value(device.id, target)?;
    Ok(())
}

pub fn set_muted(
    device: &Device,
    muted: bool,
    fallback: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    ensure_current_device(device)?;

    let scope = device.direction.scope();
    let elements = writable_mute_elements(device.id, scope);
    if !elements.is_empty() {
        let value = u32::from(muted);
        for element in elements {
            let address = AudioObjectPropertyAddress {
                mSelector: PROPERTY_MUTE,
                mScope: scope,
                mElement: element,
            };
            set_property_value(device.id, &address, &value)?;
        }
        return Ok(());
    }
    if device.direction == Direction::Output {
        fallback()
    } else {
        Err(format!("{} mute control cannot be changed", device.name))
    }
}

pub fn select(device: &Device) -> Result<(), String> {
    ensure_current_device(device)?;
    if !has_streams(device.id, device.direction.scope())
        || !can_be_default(device.id, device.direction.scope())
    {
        return Err(format!(
            "{} cannot be the default {}",
            device.name,
            device.direction.label()
        ));
    }
    if default_device_id(device.direction)? == device.id {
        return Ok(());
    }
    let address = property_address(device.direction.default_property(), SCOPE_GLOBAL);
    set_property_value(SYSTEM_OBJECT, &address, &device.id)
}

fn device_is_alive(id: AudioObjectId) -> bool {
    get_property::<u32>(id, PROPERTY_IS_ALIVE, SCOPE_GLOBAL).is_ok_and(|alive| alive != 0)
}

pub fn device_is_current(device: &Device) -> bool {
    device_is_alive(device.id) && get_cf_string(device.id, PROPERTY_UID).is_ok_and(|uid| uid == device.uid)
}

fn ensure_current_device(device: &Device) -> Result<(), String> {
    if device_is_current(device) {
        Ok(())
    } else {
        Err(format!("{} device is no longer available", device.name))
    }
}

fn has_property(object_id: AudioObjectId, address: &AudioObjectPropertyAddress) -> bool {
    unsafe { AudioObjectHasProperty(object_id, address.into()) }
}

fn property_is_settable(
    object_id: AudioObjectId,
    address: &AudioObjectPropertyAddress,
) -> Result<bool, String> {
    let mut is_settable = 0u8;
    let status =
        unsafe { AudioObjectIsPropertySettable(object_id, address.into(), (&mut is_settable).into()) };
    if status != 0 {
        return Err(format!("CoreAudio returned status {status}"));
    }
    Ok(is_settable != 0)
}

fn set_property_value<T>(
    object_id: AudioObjectId,
    address: &AudioObjectPropertyAddress,
    value: &T,
) -> Result<(), String> {
    let status = unsafe {
        AudioObjectSetPropertyData(
            object_id,
            address.into(),
            0,
            ptr::null(),
            size_of::<T>() as u32,
            NonNull::from(value).cast(),
        )
    };
    if status != 0 {
        return Err(format!("CoreAudio returned status {status}"));
    }
    Ok(())
}

fn has_streams(device_id: AudioObjectId, scope: AudioObjectPropertyScope) -> bool {
    let address = property_address(PROPERTY_STREAMS, scope);
    let mut data_size = 0;
    unsafe {
        AudioObjectGetPropertyDataSize(
            device_id,
            (&address).into(),
            0,
            ptr::null(),
            (&mut data_size).into(),
        ) == 0
            && data_size >= size_of::<AudioObjectId>() as u32
    }
}

fn can_be_default(device_id: AudioObjectId, scope: AudioObjectPropertyScope) -> bool {
    get_property::<u32>(device_id, PROPERTY_CAN_BE_DEFAULT, scope).is_ok_and(|value| value != 0)
}

fn get_array<T: Copy>(
    object_id: AudioObjectId,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
) -> Result<Vec<T>, String> {
    get_array_with_error(object_id, selector, scope).map_err(|error| error.message())
}

fn get_array_with_error<T: Copy>(
    object_id: AudioObjectId,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
) -> Result<Vec<T>, PropertyError> {
    let address = property_address(selector, scope);
    let mut data_size = 0;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            object_id,
            (&address).into(),
            0,
            ptr::null(),
            (&mut data_size).into(),
        )
    };
    if status != 0 {
        return Err(PropertyError::Status(status));
    }

    let element_size = size_of::<T>();
    if element_size == 0 || !(data_size as usize).is_multiple_of(element_size) {
        return Err(PropertyError::InvalidData(
            "CoreAudio returned an invalid object list",
        ));
    }
    let mut values = vec![std::mem::MaybeUninit::<T>::uninit(); data_size as usize / element_size];
    if data_size == 0 {
        return Ok(Vec::new());
    }

    let mut returned_size = data_size;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object_id,
            (&address).into(),
            0,
            ptr::null(),
            (&mut returned_size).into(),
            NonNull::from(values.as_mut_slice()).cast(),
        )
    };
    if status != 0 {
        return Err(PropertyError::Status(status));
    }
    if !(returned_size as usize).is_multiple_of(element_size) || returned_size > data_size {
        return Err(PropertyError::InvalidData(
            "CoreAudio returned an invalid object list",
        ));
    }

    let count = returned_size as usize / element_size;
    let pointer = values.as_mut_ptr().cast::<T>();
    let capacity = values.capacity();
    std::mem::forget(values);
    Ok(unsafe { Vec::from_raw_parts(pointer, count, capacity) })
}

fn get_property<T: Copy>(
    object_id: AudioObjectId,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
) -> Result<T, String> {
    get_property_with_error(object_id, selector, scope).map_err(|error| error.message())
}

fn get_property_with_error<T: Copy>(
    object_id: AudioObjectId,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
) -> Result<T, PropertyError> {
    read_property(object_id, &property_address(selector, scope))
}

fn read_property<T: Copy>(
    object_id: AudioObjectId,
    address: &AudioObjectPropertyAddress,
) -> Result<T, PropertyError> {
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let mut data_size = size_of::<T>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object_id,
            address.into(),
            0,
            ptr::null(),
            (&mut data_size).into(),
            NonNull::from(&mut value).cast(),
        )
    };
    if status != 0 {
        return Err(PropertyError::Status(status));
    }
    if data_size as usize != size_of::<T>() {
        return Err(PropertyError::InvalidData(
            "CoreAudio returned a property with an unexpected size",
        ));
    }
    Ok(unsafe { value.assume_init() })
}

fn get_cf_string(object_id: AudioObjectId, selector: AudioObjectPropertySelector) -> Result<String, String> {
    get_cf_string_with_error(object_id, selector).map_err(|error| error.message())
}

fn get_cf_string_with_error(
    object_id: AudioObjectId,
    selector: AudioObjectPropertySelector,
) -> Result<String, PropertyError> {
    let address = property_address(selector, SCOPE_GLOBAL);
    let mut string: *mut CFString = ptr::null_mut();
    let mut data_size = size_of::<*mut CFString>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object_id,
            (&address).into(),
            0,
            ptr::null(),
            (&mut data_size).into(),
            NonNull::from(&mut string).cast(),
        )
    };
    let string = NonNull::new(string).map(|p| unsafe { CFRetained::from_raw(p) });
    if status != 0 {
        return Err(PropertyError::Status(status));
    }
    string
        .filter(|_| data_size as usize == size_of::<*mut CFString>())
        .map(|string| string.to_string())
        .ok_or(PropertyError::InvalidData(
            "CoreAudio returned an invalid string property",
        ))
}

#[cfg(test)]
#[test]
fn audio_names_are_decoded_as_unicode() {
    for name in ["Ryo’s AirPods", ""] {
        assert_eq!(CFString::from_str(name).to_string(), name);
    }
}

#[cfg(test)]
#[test]
fn output_volume_syncs_mute_at_zero_and_unmutes_above_zero() {
    assert_eq!(normalize_volume(Direction::Output, 0.004), 0.0);
    assert_eq!(normalize_volume(Direction::Output, 0.01), 0.01);
    assert_eq!(normalize_volume(Direction::Input, 0.004), 0.004);
    assert_eq!(target_output_mute(Direction::Output, 0.0), Some(true));
    assert_eq!(target_output_mute(Direction::Output, 0.004), Some(true));
    assert_eq!(target_output_mute(Direction::Output, 0.01), Some(false));
    assert_eq!(target_output_mute(Direction::Output, 1.0), Some(false));
    assert_eq!(target_output_mute(Direction::Input, 0.0), None);
    assert_eq!(target_output_mute(Direction::Input, 0.5), None);

    assert!(should_update_mute(Some(false), true));
    assert!(!should_update_mute(Some(true), true));
    assert!(should_update_mute(Some(true), false));
    assert!(!should_update_mute(Some(false), false));
    assert!(should_update_mute(None, true));
    assert_eq!(mute_target_elements(true), &[ELEMENT_MAIN]);
    assert_eq!(mute_target_elements(false), &[1, 2]);
    assert_eq!(average_volume(&[]), None);
    assert_eq!(average_volume(&[0.5]), Some(0.5));
    assert_eq!(average_volume(&[0.4, 0.6]), Some(0.5));
}

fn property_address(
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: ELEMENT_MAIN,
    }
}

unsafe extern "C-unwind" fn audio_property_changed(
    _object_id: AudioObjectId,
    _number_addresses: u32,
    _addresses: NonNull<AudioObjectPropertyAddress>,
    client_data: *mut c_void,
) -> OsStatus {
    let _ = callback::dispatch(client_data, |callback: &WatchCallback| callback());
    0
}
