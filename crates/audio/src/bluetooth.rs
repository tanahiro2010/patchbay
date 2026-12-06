use device_switcher_types::{BluetoothDevice, canonical_address};
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::AnyClass,
};
use objc2_foundation::NSArray;
use objc2_io_bluetooth::{IOBluetoothDevice, IOBluetoothSDPServiceRecord};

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

/// Lists paired devices and any audio capabilities advertised in their cached records.
pub fn paired_devices() -> Result<Vec<BluetoothDevice>, String> {
    autoreleasepool(|_| {
        Ok(paired_device_iter()?
            .filter_map(|device| {
                let address = address_string(&device)?;
                let name = device_name(&device, &address);
                let (has_output, has_input) = capabilities(&device);
                Some(BluetoothDevice {
                    name,
                    address,
                    connected: unsafe { device.isConnected() },
                    has_output,
                    has_input,
                })
            })
            .collect())
    })
}

/// Synchronously asks macOS to open a Bluetooth connection for this known audio route.
///
/// The IOBluetooth call can block while macOS attempts the connection. Run it away from
/// the UI thread.
pub fn reconnect(address: &str) -> Result<(), String> {
    with_paired_device(address, |device, name| {
        if unsafe { device.isConnected() } {
            return Err(format!("{name} already has a Bluetooth connection"));
        }

        let status = unsafe { device.openConnection() };
        if status == 0 || unsafe { device.isConnected() } {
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
        if !unsafe { device.isConnected() } {
            return Ok(());
        }

        let status = unsafe { device.closeConnection() };
        if status == 0 || !unsafe { device.isConnected() } {
            Ok(())
        } else {
            Err(format!(
                "Could not disconnect from {name} (IOBluetooth status 0x{:08x})",
                status as u32
            ))
        }
    })
}

fn capabilities(device: &IOBluetoothDevice) -> (bool, bool) {
    let class = unsafe { device.classOfDevice() };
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

fn cached_audio_services(device: &IOBluetoothDevice) -> (bool, bool) {
    let Some(services) = (unsafe { device.services() }) else {
        return (false, false);
    };
    let mut has_headset_service = false;
    let mut has_audio_sink_service = false;
    for service in services
        .iter()
        .filter_map(|service| service.downcast::<IOBluetoothSDPServiceRecord>().ok())
    {
        unsafe {
            has_headset_service |= service.matchesUUID16(SDP_UUID_HEADSET)
                || service.matchesUUID16(SDP_UUID_HANDS_FREE);
            has_audio_sink_service |= service.matchesUUID16(SDP_UUID_AUDIO_SINK);
        }
        if has_headset_service && has_audio_sink_service {
            break;
        }
    }

    (has_headset_service, has_audio_sink_service)
}

fn with_paired_device(
    address: &str,
    action: impl FnOnce(&IOBluetoothDevice, &str) -> Result<(), String>,
) -> Result<(), String> {
    autoreleasepool(|_| {
        let device = paired_device_iter()?
            .find(|device| address_string(device).as_deref() == Some(address))
            .ok_or_else(|| "The Bluetooth device is no longer paired".to_owned())?;
        action(&device, &device_name(&device, address))
    })
}

fn paired_device_iter() -> Result<impl Iterator<Item = Retained<IOBluetoothDevice>>, String> {
    if AnyClass::get(c"IOBluetoothDevice").is_none() {
        return Err("IOBluetooth is unavailable".to_owned());
    }
    let devices: Option<Retained<NSArray>> = unsafe { IOBluetoothDevice::pairedDevices() };
    Ok(devices
        .into_iter()
        .flatten()
        .filter_map(|device| device.downcast().ok()))
}

fn device_name(device: &IOBluetoothDevice, address: &str) -> String {
    unsafe { device.nameOrAddress() }
        .map(|name| name.to_string())
        .filter(|name| canonical_address(name).as_deref() != Some(address))
        .unwrap_or_else(|| address.to_owned())
}

fn address_string(device: &IOBluetoothDevice) -> Option<String> {
    canonical_address(&unsafe { device.addressString() }?.to_string())
}
