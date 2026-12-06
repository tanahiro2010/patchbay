use std::ffi::{CStr, c_char, c_void};
use std::mem::transmute;
use std::ptr;

type Id = *mut c_void;
type Sel = *mut c_void;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BluetoothDevice {
    pub uid: Option<String>,
    pub name: String,
    pub address: String,
    pub connected: bool,
    pub has_output: bool,
    pub has_input: bool,
}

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

/// Resolves a previously known CoreAudio Bluetooth route UID to its paired device.
pub fn paired_device_for_uid(uid: &str) -> Result<Option<BluetoothDevice>, String> {
    let Some(address) = address_from_audio_uid(uid) else {
        return Ok(None);
    };

    let _pool = AutoreleasePool::new();
    let devices = paired_devices()?;
    let count = send_usize(devices, selector(c"count"));

    for index in 0..count {
        let device = unsafe { send_id_usize(devices, selector(c"objectAtIndex:"), index) };
        if address_string(device).as_deref() != Some(address.as_str()) {
            continue;
        }

        let name = string_property(device, c"nameOrAddress")
            .filter(|name| canonical_address(name).as_deref() != Some(address.as_str()))
            .unwrap_or_else(|| address.clone());

        return Ok(Some(BluetoothDevice {
            uid: Some(uid.to_owned()),
            name,
            address,
            connected: send_bool(device, selector(c"isConnected")),
            has_output: capabilities(device).0,
            has_input: capabilities(device).1,
        }));
    }

    Ok(None)
}

/// Returns paired devices with sufficient cached evidence that they provide Bluetooth audio.
pub fn paired_audio_devices() -> Result<Vec<BluetoothDevice>, String> {
    let _pool = AutoreleasePool::new();
    let devices = paired_devices()?;
    let count = send_usize(devices, selector(c"count"));
    let mut audio_devices = Vec::new();

    for index in 0..count {
        let device = unsafe { send_id_usize(devices, selector(c"objectAtIndex:"), index) };
        let (has_output, has_input) = capabilities(device);
        if !has_output && !has_input {
            continue;
        }

        let Some(address) = address_string(device) else {
            continue;
        };
        let name = string_property(device, c"nameOrAddress")
            .filter(|name| canonical_address(name).as_deref() != Some(address.as_str()))
            .unwrap_or_else(|| address.clone());

        audio_devices.push(BluetoothDevice {
            uid: None,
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
pub fn reconnect(uid: &str) -> Result<(), String> {
    with_route_device(uid, |device, name| {
        if send_bool(device, selector(c"isConnected")) {
            return Ok(());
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
pub fn disconnect(uid: &str) -> Result<(), String> {
    with_route_device(uid, |device, name| {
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

/// Extracts a Bluetooth MAC address from a CoreAudio route UID and normalises it to
/// uppercase, hyphen-separated octets.
pub fn address_from_audio_uid(uid: &str) -> Option<String> {
    if let Some((address, direction)) = uid.rsplit_once(':')
        && matches!(direction, "input" | "output")
        && let Some(address) = canonical_address(address)
    {
        return Some(address);
    }
    let lower = uid.to_ascii_lowercase();
    let bluetooth_marker = lower.find("bluetooth")?;
    let suffix = &uid.as_bytes()[bluetooth_marker + "bluetooth".len()..];

    for start in 0..suffix.len() {
        if let Some(address) = parse_address_at(suffix, start) {
            return Some(address);
        }
    }

    None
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

fn with_route_device(
    uid: &str,
    action: impl FnOnce(Id, &str) -> Result<(), String>,
) -> Result<(), String> {
    let address = address_from_audio_uid(uid)
        .ok_or_else(|| "The selected device is not a Bluetooth audio route".to_owned())?;
    let _pool = AutoreleasePool::new();
    let devices = paired_devices()?;
    let count = send_usize(devices, selector(c"count"));

    for index in 0..count {
        let device = unsafe { send_id_usize(devices, selector(c"objectAtIndex:"), index) };
        if address_string(device).as_deref() == Some(address.as_str()) {
            let name = string_property(device, c"nameOrAddress")
                .filter(|name| canonical_address(name).as_deref() != Some(address.as_str()))
                .unwrap_or_else(|| address.clone());
            return action(device, &name);
        }
    }

    Err("The Bluetooth device is no longer paired".to_owned())
}

fn paired_devices() -> Result<Id, String> {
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

fn canonical_address(value: &str) -> Option<String> {
    parse_address_at(value.as_bytes(), 0).filter(|_| {
        let separator_count = value
            .bytes()
            .filter(|byte| *byte == b'-' || *byte == b':')
            .count();
        (value.len() == 12 && separator_count == 0) || (value.len() == 17 && separator_count == 5)
    })
}

fn parse_address_at(value: &[u8], start: usize) -> Option<String> {
    let mut octets = [0_u8; 6];
    let mut index = start;

    for (octet_index, octet) in octets.iter_mut().enumerate() {
        let high = hex_value(*value.get(index)?)?;
        let low = hex_value(*value.get(index + 1)?)?;
        *octet = (high << 4) | low;
        index += 2;

        if octet_index != 5 {
            match value.get(index).copied()? {
                b'-' | b':' => index += 1,
                byte if hex_value(byte).is_some() => {}
                _ => return None,
            }
        }
    }

    Some(
        octets
            .iter()
            .map(|octet| format!("{octet:02X}"))
            .collect::<Vec<_>>()
            .join("-"),
    )
}

fn hex_value(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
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

#[cfg(test)]
mod tests {
    use super::address_from_audio_uid;

    #[test]
    fn recognises_native_bluetooth_route_uids() {
        let expected = Some("08-00-27-10-20-3A".to_owned());
        assert_eq!(address_from_audio_uid("08-00-27-10-20-3a:input"), expected);
        assert_eq!(address_from_audio_uid("08:00:27:10:20:3A:output"), expected);
        assert_eq!(address_from_audio_uid("USB:08-00-27-10-20-3A:input"), None);
    }
}
