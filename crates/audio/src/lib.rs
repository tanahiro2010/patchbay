use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::mem::size_of;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub mod airpods;
mod better_display;
mod bluetooth;

pub use bluetooth::{
    BluetoothDevice, address_from_audio_uid, disconnect, paired_devices, reconnect,
};

type AudioObjectId = u32;
type AudioObjectPropertySelector = u32;
type AudioObjectPropertyScope = u32;
type AudioObjectPropertyElement = u32;
type OsStatus = i32;
type CfIndex = isize;
type CfStringRef = *const c_void;
type AudioObjectPropertyListenerProc = unsafe extern "C" fn(
    AudioObjectId,
    u32,
    *const AudioObjectPropertyAddress,
    *mut c_void,
) -> OsStatus;

const SYSTEM_OBJECT: AudioObjectId = 1;
const SCOPE_GLOBAL: AudioObjectPropertyScope = u32::from_be_bytes(*b"glob");
const SCOPE_INPUT: AudioObjectPropertyScope = u32::from_be_bytes(*b"inpt");
const SCOPE_OUTPUT: AudioObjectPropertyScope = u32::from_be_bytes(*b"outp");
const ELEMENT_MAIN: AudioObjectPropertyElement = 0;

const PROPERTY_DEVICES: AudioObjectPropertySelector = u32::from_be_bytes(*b"dev#");
const PROPERTY_DEFAULT_OUTPUT: AudioObjectPropertySelector = u32::from_be_bytes(*b"dOut");
const PROPERTY_DEFAULT_INPUT: AudioObjectPropertySelector = u32::from_be_bytes(*b"dIn ");
const PROPERTY_NAME: AudioObjectPropertySelector = u32::from_be_bytes(*b"lnam");
const PROPERTY_UID: AudioObjectPropertySelector = u32::from_be_bytes(*b"uid ");
const PROPERTY_TRANSPORT: AudioObjectPropertySelector = u32::from_be_bytes(*b"tran");
const TRANSPORT_BUILT_IN: u32 = u32::from_be_bytes(*b"bltn");
const TRANSPORT_BLUETOOTH: u32 = u32::from_be_bytes(*b"blue");
const TRANSPORT_BLUETOOTH_LE: u32 = u32::from_be_bytes(*b"blea");
const PROPERTY_IS_ALIVE: AudioObjectPropertySelector = u32::from_be_bytes(*b"livn");
const PROPERTY_STREAMS: AudioObjectPropertySelector = u32::from_be_bytes(*b"stm#");
const PROPERTY_CAN_BE_DEFAULT: AudioObjectPropertySelector = u32::from_be_bytes(*b"dflt");
const PROPERTY_PROCESS_OBJECTS: AudioObjectPropertySelector = u32::from_be_bytes(*b"prs#");
const PROPERTY_PROCESS_DEVICES: AudioObjectPropertySelector = u32::from_be_bytes(*b"pdv#");
const PROPERTY_PROCESS_RUNNING_INPUT: AudioObjectPropertySelector = u32::from_be_bytes(*b"piri");
const PROPERTY_PROCESS_RUNNING_OUTPUT: AudioObjectPropertySelector = u32::from_be_bytes(*b"piro");
const PROPERTY_VOLUME_SCALAR: AudioObjectPropertySelector = u32::from_be_bytes(*b"volm");
const PROPERTY_VIRTUAL_MAIN_VOLUME: AudioObjectPropertySelector = u32::from_be_bytes(*b"vmvc");
const PROPERTY_MUTE: AudioObjectPropertySelector = u32::from_be_bytes(*b"mute");
const BAD_OBJECT_STATUS: OsStatus = i32::from_be_bytes(*b"!obj");
const PROPERTY_ADDRESSES: [AudioObjectPropertyAddress; 3] = [
    AudioObjectPropertyAddress {
        selector: PROPERTY_DEVICES,
        scope: SCOPE_GLOBAL,
        element: ELEMENT_MAIN,
    },
    AudioObjectPropertyAddress {
        selector: PROPERTY_DEFAULT_OUTPUT,
        scope: SCOPE_GLOBAL,
        element: ELEMENT_MAIN,
    },
    AudioObjectPropertyAddress {
        selector: PROPERTY_DEFAULT_INPUT,
        scope: SCOPE_GLOBAL,
        element: ELEMENT_MAIN,
    },
];
const UTF8_ENCODING: u32 = 0x0800_0100;

#[repr(C)]
struct AudioObjectPropertyAddress {
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
    element: AudioObjectPropertyElement,
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(
        object_id: AudioObjectId,
        address: *const AudioObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        data_size: *mut u32,
    ) -> OsStatus;

    fn AudioObjectGetPropertyData(
        object_id: AudioObjectId,
        address: *const AudioObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        data_size: *mut u32,
        data: *mut c_void,
    ) -> OsStatus;

    fn AudioObjectSetPropertyData(
        object_id: AudioObjectId,
        address: *const AudioObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        data_size: u32,
        data: *const c_void,
    ) -> OsStatus;

    fn AudioObjectIsPropertySettable(
        object_id: AudioObjectId,
        address: *const AudioObjectPropertyAddress,
        is_settable: *mut u8,
    ) -> OsStatus;

    fn AudioObjectHasProperty(
        object_id: AudioObjectId,
        address: *const AudioObjectPropertyAddress,
    ) -> u8;

    fn AudioObjectAddPropertyListener(
        object_id: AudioObjectId,
        address: *const AudioObjectPropertyAddress,
        listener: AudioObjectPropertyListenerProc,
        client_data: *mut c_void,
    ) -> OsStatus;

    fn AudioObjectRemovePropertyListener(
        object_id: AudioObjectId,
        address: *const AudioObjectPropertyAddress,
        listener: AudioObjectPropertyListenerProc,
        client_data: *mut c_void,
    ) -> OsStatus;
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioHardwareServiceHasProperty(
        object_id: AudioObjectId,
        address: *const AudioObjectPropertyAddress,
    ) -> u8;

    fn AudioHardwareServiceIsPropertySettable(
        object_id: AudioObjectId,
        address: *const AudioObjectPropertyAddress,
        is_settable: *mut u8,
    ) -> OsStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetLength(string: CfStringRef) -> CfIndex;
    fn CFStringGetMaximumSizeForEncoding(length: CfIndex, encoding: u32) -> CfIndex;
    fn CFStringGetCString(
        string: CfStringRef,
        buffer: *mut i8,
        buffer_size: CfIndex,
        encoding: u32,
    ) -> bool;
    fn CFRelease(value: *const c_void);
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Direction {
    Output,
    Input,
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Output => "Output",
            Self::Input => "Input",
        }
    }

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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Device {
    pub id: u32,
    pub uid: String,
    pub name: String,
    pub direction: Direction,
    pub active: bool,
    pub available: bool,
    pub can_be_default: bool,
    pub bluetooth: bool,
    pub built_in: bool,
    pub supports_stereo_hfp: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveRoute {
    pub id: u32,
    pub name: String,
    pub direction: Direction,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    pub volume: Option<f32>,
    pub muted: Option<bool>,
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

static NEXT_WATCHER_ID: AtomicUsize = AtomicUsize::new(1);
type WatchCallback = Arc<dyn Fn() + Send + Sync>;
static WATCHERS: OnceLock<Mutex<HashMap<usize, WatchCallback>>> = OnceLock::new();

pub struct Watcher {
    id: usize,
    object_id: AudioObjectId,
    addresses: Vec<AudioObjectPropertyAddress>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        for address in &self.addresses {
            unsafe {
                AudioObjectRemovePropertyListener(
                    self.object_id,
                    address,
                    audio_property_changed,
                    self.id as *mut c_void,
                );
            }
        }
        if let Some(watchers) = WATCHERS.get()
            && let Ok(mut watchers) = watchers.lock()
        {
            watchers.remove(&self.id);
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
    let addresses = [
        available
            .volume
            .map(|_| property_address(PROPERTY_VOLUME_SCALAR, scope)),
        available
            .muted
            .map(|_| property_address(PROPERTY_MUTE, scope)),
    ];
    watch_properties(device.id, addresses.into_iter().flatten(), on_change)
}

fn watch_properties(
    object_id: AudioObjectId,
    addresses: impl IntoIterator<Item = AudioObjectPropertyAddress>,
    on_change: impl Fn() + Send + Sync + 'static,
) -> Result<Watcher, String> {
    let id = NEXT_WATCHER_ID
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            current.checked_add(1)
        })
        .map_err(|_| "Audio device watcher identifier space is exhausted".to_owned())?;
    let client_data = id as *mut c_void;
    let watchers = WATCHERS.get_or_init(|| Mutex::new(HashMap::new()));
    watchers
        .lock()
        .map_err(|_| "Audio device watcher registry is unavailable".to_owned())?
        .insert(id, Arc::new(on_change));

    let mut watcher = Watcher {
        id,
        object_id,
        addresses: Vec::new(),
    };
    for address in addresses {
        let status = unsafe {
            AudioObjectAddPropertyListener(object_id, &address, audio_property_changed, client_data)
        };
        if status != 0 {
            return Err(format!(
                "Could not watch audio device changes: CoreAudio returned status {status}"
            ));
        }
        watcher.addresses.push(address);
    }

    Ok(watcher)
}

pub fn devices() -> Result<Vec<Device>, String> {
    let device_ids = get_array::<AudioObjectId>(SYSTEM_OBJECT, PROPERTY_DEVICES, SCOPE_GLOBAL)?;

    let mut devices = Vec::new();
    for id in device_ids {
        if !device_is_alive(id) {
            continue;
        }
        let (Ok(name), Ok(uid)) = (
            get_cf_string(id, PROPERTY_NAME),
            get_cf_string(id, PROPERTY_UID),
        ) else {
            continue;
        };
        let transport = get_property::<u32>(id, PROPERTY_TRANSPORT, SCOPE_GLOBAL).ok();
        let bluetooth = matches!(
            transport,
            Some(TRANSPORT_BLUETOOTH | TRANSPORT_BLUETOOTH_LE)
        ) || address_from_audio_uid(&uid).is_some();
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
                supports_stereo_hfp: direction == Direction::Output
                    && airpods::supports_stereo_hfp(id),
            });
        }
    }
    devices.retain(|device| device_is_alive(device.id));
    for direction in [Direction::Input, Direction::Output] {
        if let Ok(id) = default_device_id(direction) {
            for device in devices
                .iter_mut()
                .filter(|device| device.direction == direction)
            {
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

    let process_ids =
        get_array::<AudioObjectId>(SYSTEM_OBJECT, PROPERTY_PROCESS_OBJECTS, SCOPE_GLOBAL)?;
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

            let running =
                match get_property_with_error::<u32>(process_id, running_property, SCOPE_GLOBAL) {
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
                routes
                    .entry((route.id, route.direction))
                    .or_insert(route.name);
            }
        }
    }

    let mut routes = routes
        .into_iter()
        .map(|((id, direction), name)| ActiveRoute {
            id,
            name,
            direction,
        })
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
        return Controls {
            volume: None,
            muted: None,
        };
    }

    let volume_address = property_address(PROPERTY_VOLUME_SCALAR, device.direction.scope());
    let volume = get_property::<f32>(device.id, PROPERTY_VOLUME_SCALAR, device.direction.scope())
        .ok()
        .filter(|volume| volume.is_finite() && (0.0..=1.0).contains(volume))
        .filter(|_| property_is_settable(device.id, &volume_address).unwrap_or(false));

    let mute_address = property_address(PROPERTY_MUTE, device.direction.scope());
    let muted = get_property::<u32>(device.id, PROPERTY_MUTE, device.direction.scope())
        .ok()
        .filter(|_| property_is_settable(device.id, &mute_address).unwrap_or(false))
        .map(|muted| muted != 0);

    Controls { volume, muted }
}

pub fn macos_controls_volume(device: &Device) -> bool {
    if device.direction != Direction::Output || !device_is_current(device) {
        return true;
    }
    let address = property_address(PROPERTY_VIRTUAL_MAIN_VOLUME, SCOPE_OUTPUT);
    let virtual_main = probe_property_access(
        device.id,
        &address,
        AudioHardwareServiceHasProperty,
        AudioHardwareServiceIsPropertySettable,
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
        || (0..=1).any(|element| {
            output_property_access(device.id, PROPERTY_MUTE, element).owned_by_macos()
        })
}

fn output_property_access(id: u32, selector: u32, element: u32) -> PropertyAccess {
    probe_property_access(
        id,
        &AudioObjectPropertyAddress {
            selector,
            scope: SCOPE_OUTPUT,
            element,
        },
        AudioObjectHasProperty,
        AudioObjectIsPropertySettable,
    )
}

fn probe_property_access(
    id: AudioObjectId,
    address: &AudioObjectPropertyAddress,
    has_property: unsafe extern "C" fn(AudioObjectId, *const AudioObjectPropertyAddress) -> u8,
    is_property_settable: unsafe extern "C" fn(
        AudioObjectId,
        *const AudioObjectPropertyAddress,
        *mut u8,
    ) -> OsStatus,
) -> PropertyAccess {
    if unsafe { has_property(id, address) } == 0 {
        return PropertyAccess::Absent;
    }
    let mut is_settable = 0;
    match unsafe { is_property_settable(id, address, &mut is_settable) } {
        0 if is_settable != 0 => PropertyAccess::Settable,
        0 => PropertyAccess::ReadOnly,
        _ => PropertyAccess::QueryFailed,
    }
}

pub fn better_display_running() -> bool {
    better_display::running_executable().is_some()
}

pub fn set_volume(device: &Device, value: f32) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err("Volume must be between 0 and 1".to_owned());
    }
    ensure_current_device(device)?;

    let address = property_address(PROPERTY_VOLUME_SCALAR, device.direction.scope());
    match property_is_settable(device.id, &address) {
        Ok(true) => set_property_value(device.id, &address, &value),
        Ok(false) | Err(_) if device.direction == Direction::Output => {
            if better_display::controls(device)
                .and_then(|controls| controls.volume)
                .is_some()
            {
                better_display::set_volume(device, value)
            } else {
                let display = monitor_for_audio(device)?;
                device_switcher_display::set_volume(&display, value)
            }
        }
        Ok(false) => Err(format!("{} volume control cannot be changed", device.name)),
        Err(error) => Err(error),
    }
}

pub fn external_controls(device: &Device) -> Option<Controls> {
    if device.direction != Direction::Output || !device_is_current(device) {
        return None;
    }
    let mut controls = better_display::controls(device).unwrap_or_default();
    if (controls.volume.is_none() || controls.muted.is_none())
        && let Ok(display) = monitor_for_audio(device)
    {
        controls.volume = controls
            .volume
            .or_else(|| device_switcher_display::volume(&display));
        controls.muted = controls
            .muted
            .or_else(|| device_switcher_display::muted(&display));
    }
    (controls.volume.is_some() || controls.muted.is_some()).then_some(controls)
}

pub fn monitor_for_audio(device: &Device) -> Result<device_switcher_display::Display, String> {
    device_switcher_display::display_for_audio(&device.name).ok_or_else(|| {
        format!(
            "Could not resolve {} to a controllable display",
            device.name
        )
    })
}

pub fn set_muted(device: &Device, muted: bool) -> Result<(), String> {
    ensure_current_device(device)?;

    let address = property_address(PROPERTY_MUTE, device.direction.scope());
    match property_is_settable(device.id, &address) {
        Ok(true) => {
            let value = u32::from(muted);
            set_property_value(device.id, &address, &value)
        }
        Ok(false) | Err(_) if device.direction == Direction::Output => {
            if better_display::controls(device)
                .and_then(|controls| controls.muted)
                .is_some()
            {
                better_display::set_muted(device, muted)
            } else {
                let display = monitor_for_audio(device)?;
                device_switcher_display::set_muted(&display, muted)
            }
        }
        Ok(false) => Err(format!("{} mute control cannot be changed", device.name)),
        Err(error) => Err(error),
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
    device_is_alive(device.id)
        && get_cf_string(device.id, PROPERTY_UID).is_ok_and(|uid| uid == device.uid)
}

fn ensure_current_device(device: &Device) -> Result<(), String> {
    if device_is_current(device) {
        Ok(())
    } else {
        Err(format!("{} device is no longer available", device.name))
    }
}

fn property_is_settable(
    object_id: AudioObjectId,
    address: &AudioObjectPropertyAddress,
) -> Result<bool, String> {
    let mut is_settable = 0u8;
    let status = unsafe { AudioObjectIsPropertySettable(object_id, address, &mut is_settable) };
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
            address,
            0,
            ptr::null(),
            size_of::<T>() as u32,
            value as *const T as *const c_void,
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
        AudioObjectGetPropertyDataSize(device_id, &address, 0, ptr::null(), &mut data_size) == 0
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
        AudioObjectGetPropertyDataSize(object_id, &address, 0, ptr::null(), &mut data_size)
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
            &address,
            0,
            ptr::null(),
            &mut returned_size,
            values.as_mut_ptr().cast(),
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
            address,
            0,
            ptr::null(),
            &mut data_size,
            value.as_mut_ptr().cast(),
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

fn get_cf_string(
    object_id: AudioObjectId,
    selector: AudioObjectPropertySelector,
) -> Result<String, String> {
    get_cf_string_with_error(object_id, selector).map_err(|error| error.message())
}

fn get_cf_string_with_error(
    object_id: AudioObjectId,
    selector: AudioObjectPropertySelector,
) -> Result<String, PropertyError> {
    let address = property_address(selector, SCOPE_GLOBAL);
    let mut string: CfStringRef = ptr::null();
    let mut data_size = size_of::<CfStringRef>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object_id,
            &address,
            0,
            ptr::null(),
            &mut data_size,
            &mut string as *mut CfStringRef as *mut c_void,
        )
    };
    if status != 0 {
        if !string.is_null() {
            unsafe { CFRelease(string) };
        }
        return Err(PropertyError::Status(status));
    }
    if data_size as usize != size_of::<CfStringRef>() || string.is_null() {
        if !string.is_null() {
            unsafe { CFRelease(string) };
        }
        return Err(PropertyError::InvalidData(
            "CoreAudio returned an invalid string property",
        ));
    }

    let value = unsafe { cf_string_to_string(string) };
    unsafe { CFRelease(string) };
    value
}

unsafe fn cf_string_to_string(string: CfStringRef) -> Result<String, PropertyError> {
    let length = unsafe { CFStringGetLength(string) };
    let capacity = unsafe { CFStringGetMaximumSizeForEncoding(length, UTF8_ENCODING) };
    if !(0..isize::MAX).contains(&capacity) {
        return Err(PropertyError::InvalidData(
            "CoreAudio returned an invalid string length",
        ));
    }

    let mut buffer = vec![0u8; capacity as usize + 1];
    let converted = unsafe {
        CFStringGetCString(
            string,
            buffer.as_mut_ptr().cast(),
            buffer.len() as CfIndex,
            UTF8_ENCODING,
        )
    };
    if !converted {
        return Err(PropertyError::InvalidData(
            "Could not decode an audio device string",
        ));
    }
    let value = unsafe { CStr::from_ptr(buffer.as_ptr().cast()) };
    Ok(value.to_string_lossy().into_owned())
}

fn property_address(
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        selector,
        scope,
        element: ELEMENT_MAIN,
    }
}

unsafe extern "C" fn audio_property_changed(
    _object_id: AudioObjectId,
    _number_addresses: u32,
    _addresses: *const AudioObjectPropertyAddress,
    client_data: *mut c_void,
) -> OsStatus {
    let id = client_data as usize;
    let callback = WATCHERS
        .get()
        .and_then(|watchers| watchers.lock().ok())
        .and_then(|watchers| watchers.get(&id).cloned());

    if let Some(callback) = callback {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback()));
    }
    0
}
