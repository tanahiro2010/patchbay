use std::ffi::{CStr, c_char, c_void};
use std::mem::transmute;
use std::ptr;

type Id = *mut c_void;
type Sel = *mut c_void;

use device_switcher_types::{BluetoothDevice, canonical_address};

const DEVICE_CLASS_AUDIO: u32 = 0x04;
const MINOR_AUDIO_HEADSET: u32 = 0x01;
const MINOR_AUDIO_HANDS_FREE: u32 = 0x02;
const MINOR_AUDIO_MICROPHONE: u32 = 0x04;
const MINOR_AUDIO_LOUDSPEAKER: u32 = 0x05;
const MINOR_AUDIO_HEADPHONES: u32 = 0x06;
const MINOR_AUDIO_PORTABLE: u32 = 0x07;
const MINOR_AUDIO_CAR: u32 = 0x08;
const MINOR_AUDIO_SET_TOP_BOX: u32 = 0x09;
const MINOR_AUDIO_HIFI: u32 = 0x0a;
const MINOR_AUDIO_VCR: u32 = 0x0b;
const MINOR_AUDIO_VIDEO_DISPLAY_AND_LOUDSPEAKER: u32 = 0x0f;
const SERVICE_CLASS_RENDERING: u32 = 0x020;
const SERVICE_CLASS_CAPTURING: u32 = 0x040;
const SDP_UUID_HEADSET: u16 = 0x1108;
const SDP_UUID_AUDIO_SINK: u16 = 0x110b;
const SDP_UUID_HANDS_FREE: u16 = 0x111e;

#[link(name = "IOBluetooth", kind = "framework")]
unsafe extern "C" {}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

struct AutoreleasePool(*mut c_void);

impl AutoreleasePool {
    fn new() -> Self {
        Self(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Drop for AutoreleasePool {
    fn drop(&mut self) {
        unsafe { objc_autoreleasePoolPop(self.0) };
    }
}

/// Lists paired devices and any audio capabilities advertised in their cached records.
pub fn paired_devices() -> Result<Vec<BluetoothDevice>, String> {
    let _pool = AutoreleasePool::new();
    let devices = paired_device_array()?;
    let count = send_usize(devices, selector(c"count"));
    let mut audio_devices = Vec::new();

    for index in 0..count {
        let device = unsafe { send_id_usize(devices, selector(c"objectAtIndex:"), index) };
        let Some(address) = address_string(device) else {
            continue;
        };
        let name = device_name(device, &address);
        let (has_output, has_input) = capabilities(device);

        audio_devices.push(BluetoothDevice {
            name,
            address,
            connected: send_bool(device, selector(c"isConnected")),
            has_output,
            has_input,
        });
    }

    Ok(audio_devices)
}

/// Synchronously asks macOS to open a Bluetooth connection for this known audio route.
///
/// The IOBluetooth call can block while macOS attempts the connection. Run it away from
/// the UI thread.
pub fn reconnect(address: &str) -> Result<(), String> {
    with_paired_device(address, |device, name| {
        if send_bool(device, selector(c"isConnected")) {
            return Err(format!("{name} already has a Bluetooth connection"));
        }

        let status = send_i32(device, selector(c"openConnection"));
        if status == 0 || send_bool(device, selector(c"isConnected")) {
            Ok(())
        } else {
            Err(format!(
                "Could not reconnect to {name} (IOBluetooth status 0x{:08x})",
                status as u32
            ))
        }
    })
}

/// Synchronously closes the Bluetooth connection for this known audio route.
pub fn disconnect(address: &str) -> Result<(), String> {
    with_paired_device(address, |device, name| {
        if !send_bool(device, selector(c"isConnected")) {
            return Ok(());
        }

        let status = send_i32(device, selector(c"closeConnection"));
        if status == 0 || !send_bool(device, selector(c"isConnected")) {
            Ok(())
        } else {
            Err(format!(
                "Could not disconnect from {name} (IOBluetooth status 0x{:08x})",
                status as u32
            ))
        }
    })
}

fn capabilities(device: Id) -> (bool, bool) {
    let class = send_u32(device, selector(c"classOfDevice"));
    let device_major = (class & 0x0000_1f00) >> 8;
    let device_minor = (class & 0x0000_00fc) >> 2;
    let service_classes = (class & 0x00ff_e000) >> 13;
    let is_audio_class = device_major == DEVICE_CLASS_AUDIO;

    let headset_class =
        is_audio_class && matches!(device_minor, MINOR_AUDIO_HEADSET | MINOR_AUDIO_HANDS_FREE);
    let microphone_class = is_audio_class && device_minor == MINOR_AUDIO_MICROPHONE;
    let output_class = is_audio_class
        && matches!(
            device_minor,
            MINOR_AUDIO_HEADSET
                | MINOR_AUDIO_HANDS_FREE
                | MINOR_AUDIO_LOUDSPEAKER
                | MINOR_AUDIO_HEADPHONES
                | MINOR_AUDIO_PORTABLE
                | MINOR_AUDIO_CAR
                | MINOR_AUDIO_SET_TOP_BOX
                | MINOR_AUDIO_HIFI
                | MINOR_AUDIO_VCR
                | MINOR_AUDIO_VIDEO_DISPLAY_AND_LOUDSPEAKER
        );

    let (has_headset_service, has_audio_sink_service) = cached_audio_services(device);
    let has_input = headset_class
        || microphone_class
        || (is_audio_class && service_classes & SERVICE_CLASS_CAPTURING != 0)
        || has_headset_service;
    let has_output = output_class
        || (is_audio_class && service_classes & SERVICE_CLASS_RENDERING != 0)
        || has_headset_service
        || has_audio_sink_service;

    (has_output, has_input)
}

fn cached_audio_services(device: Id) -> (bool, bool) {
    let services = unsafe { send_id(device, selector(c"services")) };
    if services.is_null() {
        return (false, false);
    }

    let count = send_usize(services, selector(c"count"));
    let mut has_headset_service = false;
    let mut has_audio_sink_service = false;

    for index in 0..count {
        let service = unsafe { send_id_usize(services, selector(c"objectAtIndex:"), index) };
        has_headset_service |=
            send_bool_u16(service, selector(c"matchesUUID16:"), SDP_UUID_HEADSET)
                || send_bool_u16(service, selector(c"matchesUUID16:"), SDP_UUID_HANDS_FREE);
        has_audio_sink_service |=
            send_bool_u16(service, selector(c"matchesUUID16:"), SDP_UUID_AUDIO_SINK);
        if has_headset_service && has_audio_sink_service {
            break;
        }
    }

    (has_headset_service, has_audio_sink_service)
}

fn with_paired_device(
    address: &str,
    action: impl FnOnce(Id, &str) -> Result<(), String>,
) -> Result<(), String> {
    let _pool = AutoreleasePool::new();
    let devices = paired_device_array()?;
    let count = send_usize(devices, selector(c"count"));

    for index in 0..count {
        let device = unsafe { send_id_usize(devices, selector(c"objectAtIndex:"), index) };
        if address_string(device).as_deref() == Some(address) {
            let name = device_name(device, address);
            return action(device, &name);
        }
    }

    Err("The Bluetooth device is no longer paired".to_owned())
}

fn device_name(device: Id, address: &str) -> String {
    string_property(device, c"nameOrAddress")
        .filter(|name| canonical_address(name).as_deref() != Some(address))
        .unwrap_or_else(|| address.to_owned())
}

fn paired_device_array() -> Result<Id, String> {
    let class = unsafe { objc_getClass(c"IOBluetoothDevice".as_ptr()) };
    if class.is_null() {
        return Err("IOBluetooth is unavailable".to_owned());
    }

    let devices = unsafe { send_id(class, selector(c"pairedDevices")) };
    if devices.is_null() {
        Ok(ptr::null_mut())
    } else {
        Ok(devices)
    }
}

fn address_string(device: Id) -> Option<String> {
    string_property(device, c"addressString").and_then(|value| canonical_address(&value))
}

fn string_property(device: Id, property: &CStr) -> Option<String> {
    let value = unsafe { send_id(device, selector(property)) };
    if value.is_null() {
        return None;
    }

    let utf8 = unsafe { send_c_string(value, selector(c"UTF8String")) };
    if utf8.is_null() {
        return None;
    }

    unsafe { CStr::from_ptr(utf8) }
        .to_str()
        .ok()
        .map(str::to_owned)
}

fn selector(name: &CStr) -> Sel {
    unsafe { sel_registerName(name.as_ptr()) }
}

unsafe fn send_id(receiver: Id, selector: Sel) -> Id {
    let send: unsafe extern "C" fn(Id, Sel) -> Id = unsafe { transmute(objc_msgSend as *const ()) };
    unsafe { send(receiver, selector) }
}

unsafe fn send_id_usize(receiver: Id, selector: Sel, argument: usize) -> Id {
    let send: unsafe extern "C" fn(Id, Sel, usize) -> Id =
        unsafe { transmute(objc_msgSend as *const ()) };
    unsafe { send(receiver, selector, argument) }
}

fn send_usize(receiver: Id, selector: Sel) -> usize {
    let send: unsafe extern "C" fn(Id, Sel) -> usize =
        unsafe { transmute(objc_msgSend as *const ()) };
    unsafe { send(receiver, selector) }
}

fn send_bool(receiver: Id, selector: Sel) -> bool {
    let send: unsafe extern "C" fn(Id, Sel) -> i8 = unsafe { transmute(objc_msgSend as *const ()) };
    unsafe { send(receiver, selector) != 0 }
}

fn send_bool_u16(receiver: Id, selector: Sel, argument: u16) -> bool {
    let send: unsafe extern "C" fn(Id, Sel, u16) -> i8 =
        unsafe { transmute(objc_msgSend as *const ()) };
    unsafe { send(receiver, selector, argument) != 0 }
}

fn send_u32(receiver: Id, selector: Sel) -> u32 {
    let send: unsafe extern "C" fn(Id, Sel) -> u32 =
        unsafe { transmute(objc_msgSend as *const ()) };
    unsafe { send(receiver, selector) }
}

fn send_i32(receiver: Id, selector: Sel) -> i32 {
    let send: unsafe extern "C" fn(Id, Sel) -> i32 =
        unsafe { transmute(objc_msgSend as *const ()) };
    unsafe { send(receiver, selector) }
}

unsafe fn send_c_string(receiver: Id, selector: Sel) -> *const c_char {
    let send: unsafe extern "C" fn(Id, Sel) -> *const c_char =
        unsafe { transmute(objc_msgSend as *const ()) };
    unsafe { send(receiver, selector) }
}
