use std::ffi::{CStr, c_char, c_void};
use std::mem::transmute;
use std::ptr;

type Id = *mut c_void;
type Sel = *mut c_void;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BluetoothDevice {
    pub uid: String,
    pub name: String,
    pub address: String,
    pub connected: bool,
}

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
            uid: uid.to_owned(),
            name,
            address,
            connected: send_bool(device, selector(c"isConnected")),
        }));
    }

    Ok(None)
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
