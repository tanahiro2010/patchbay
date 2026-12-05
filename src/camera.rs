use std::ffi::CStr;
use std::mem::size_of;
use std::os::raw::c_char;
use std::ptr;

type ObjectId = u32;
type PropertySelector = u32;
type PropertyScope = u32;
type PropertyElement = u32;
type OsStatus = i32;
type CfIndex = isize;
type CfStringRef = *const std::ffi::c_void;

const SYSTEM_OBJECT: ObjectId = 1;
const SCOPE_GLOBAL: PropertyScope = u32::from_be_bytes(*b"glob");
const SCOPE_INPUT: PropertyScope = u32::from_be_bytes(*b"inpt");
const ELEMENT_MAIN: PropertyElement = 0;

const PROPERTY_DEVICES: PropertySelector = u32::from_be_bytes(*b"dev#");
const PROPERTY_NAME: PropertySelector = u32::from_be_bytes(*b"lnam");
const PROPERTY_STREAMS: PropertySelector = u32::from_be_bytes(*b"stm#");
const PROPERTY_IS_RUNNING_SOMEWHERE: PropertySelector = u32::from_be_bytes(*b"gone");
const UTF8_ENCODING: u32 = 0x0800_0100;

const UNKNOWN_PROPERTY_STATUS: OsStatus = i32::from_be_bytes(*b"who?");
const BAD_OBJECT_STATUS: OsStatus = i32::from_be_bytes(*b"!obj");
const BAD_DEVICE_STATUS: OsStatus = i32::from_be_bytes(*b"!dev");

#[repr(C)]
struct PropertyAddress {
    selector: PropertySelector,
    scope: PropertyScope,
    element: PropertyElement,
}

#[link(name = "CoreMediaIO", kind = "framework")]
unsafe extern "C" {
    fn CMIOObjectGetPropertyDataSize(
        object_id: ObjectId,
        address: *const PropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const std::ffi::c_void,
        data_size: *mut u32,
    ) -> OsStatus;

    fn CMIOObjectGetPropertyData(
        object_id: ObjectId,
        address: *const PropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const std::ffi::c_void,
        data_size: u32,
        data_used: *mut u32,
        data: *mut std::ffi::c_void,
    ) -> OsStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetLength(string: CfStringRef) -> CfIndex;
    fn CFStringGetMaximumSizeForEncoding(length: CfIndex, encoding: u32) -> CfIndex;
    fn CFStringGetCString(
        string: CfStringRef,
        buffer: *mut c_char,
        buffer_size: CfIndex,
        encoding: u32,
    ) -> bool;
    fn CFRelease(value: *const std::ffi::c_void);
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Camera {
    pub id: u32,
    pub name: String,
}

#[derive(Debug)]
enum PropertyError {
    Status(OsStatus),
    InvalidData(&'static str),
}

impl PropertyError {
    fn message(&self) -> String {
        match self {
            Self::Status(status) => format!("CoreMediaIO returned status {status}"),
            Self::InvalidData(message) => (*message).to_owned(),
        }
    }

    fn is_skippable_device_error(&self) -> bool {
        matches!(
            self,
            Self::Status(UNKNOWN_PROPERTY_STATUS | BAD_OBJECT_STATUS | BAD_DEVICE_STATUS)
        )
    }
}

pub fn active_cameras() -> Result<Vec<Camera>, String> {
    let device_ids = get_array(SYSTEM_OBJECT, PROPERTY_DEVICES, SCOPE_GLOBAL)
        .map_err(|error| error.message())?;
    let mut cameras = Vec::new();

    for id in device_ids {
        match active_camera(id) {
            Ok(Some(camera)) => cameras.push(camera),
            Ok(None) => {}
            Err(error) if error.is_skippable_device_error() => {}
            Err(error) => return Err(error.message()),
        }
    }

    cameras.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(cameras)
}

fn active_camera(id: ObjectId) -> Result<Option<Camera>, PropertyError> {
    if get_array::<u32>(id, PROPERTY_STREAMS, SCOPE_INPUT)?.is_empty() {
        return Ok(None);
    }

    if get_property::<u32>(id, PROPERTY_IS_RUNNING_SOMEWHERE, SCOPE_GLOBAL)? == 0 {
        return Ok(None);
    }

    let name = get_cf_string(id, PROPERTY_NAME)?;
    Ok(Some(Camera { id, name }))
}

fn get_array<T: Copy>(
    object_id: ObjectId,
    selector: PropertySelector,
    scope: PropertyScope,
) -> Result<Vec<T>, PropertyError> {
    let address = property_address(selector, scope);
    let mut data_size = 0;
    let status = unsafe {
        CMIOObjectGetPropertyDataSize(object_id, &address, 0, ptr::null(), &mut data_size)
    };
    if status != 0 {
        return Err(PropertyError::Status(status));
    }

    let element_size = size_of::<T>();
    if element_size == 0 || !(data_size as usize).is_multiple_of(element_size) {
        return Err(PropertyError::InvalidData(
            "CoreMediaIO returned an invalid object list",
        ));
    }
    if data_size == 0 {
        return Ok(Vec::new());
    }

    let count = data_size as usize / element_size;
    let mut values = vec![std::mem::MaybeUninit::<T>::uninit(); count];
    let mut returned_size = data_size;
    let status = unsafe {
        CMIOObjectGetPropertyData(
            object_id,
            &address,
            0,
            ptr::null(),
            data_size,
            &mut returned_size,
            values.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return Err(PropertyError::Status(status));
    }
    if !(returned_size as usize).is_multiple_of(element_size) || returned_size > data_size {
        return Err(PropertyError::InvalidData(
            "CoreMediaIO returned an invalid object list",
        ));
    }

    let count = returned_size as usize / element_size;
    let pointer = values.as_mut_ptr().cast::<T>();
    let capacity = values.capacity();
    std::mem::forget(values);
    Ok(unsafe { Vec::from_raw_parts(pointer, count, capacity) })
}

fn get_property<T: Copy>(
    object_id: ObjectId,
    selector: PropertySelector,
    scope: PropertyScope,
) -> Result<T, PropertyError> {
    let address = property_address(selector, scope);
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let mut data_size = size_of::<T>() as u32;
    let status = unsafe {
        CMIOObjectGetPropertyData(
            object_id,
            &address,
            0,
            ptr::null(),
            data_size,
            &mut data_size,
            value.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return Err(PropertyError::Status(status));
    }
    if data_size as usize != size_of::<T>() {
        return Err(PropertyError::InvalidData(
            "CoreMediaIO returned a property with an unexpected size",
        ));
    }
    Ok(unsafe { value.assume_init() })
}

fn get_cf_string(object_id: ObjectId, selector: PropertySelector) -> Result<String, PropertyError> {
    let address = property_address(selector, SCOPE_GLOBAL);
    let mut string: CfStringRef = ptr::null();
    let mut data_size = size_of::<CfStringRef>() as u32;
    let status = unsafe {
        CMIOObjectGetPropertyData(
            object_id,
            &address,
            0,
            ptr::null(),
            data_size,
            &mut data_size,
            &mut string as *mut CfStringRef as *mut std::ffi::c_void,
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
            "CoreMediaIO returned an invalid string property",
        ));
    }

    let value = cf_string_to_string(string);
    unsafe { CFRelease(string) };
    value
}

fn cf_string_to_string(string: CfStringRef) -> Result<String, PropertyError> {
    let length = unsafe { CFStringGetLength(string) };
    let capacity = unsafe { CFStringGetMaximumSizeForEncoding(length, UTF8_ENCODING) };
    let capacity = usize::try_from(capacity)
        .map_err(|_| PropertyError::InvalidData("CoreMediaIO returned an invalid string length"))?;
    let buffer_size = capacity.checked_add(1).ok_or(PropertyError::InvalidData(
        "CoreMediaIO returned an invalid string length",
    ))?;
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(buffer_size)
        .map_err(|_| PropertyError::InvalidData("Could not allocate a device name buffer"))?;
    buffer.resize(buffer_size, 0);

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
            "Could not decode a camera device name",
        ));
    }
    let value = unsafe { CStr::from_ptr(buffer.as_ptr().cast()) };
    Ok(value.to_string_lossy().into_owned())
}

fn property_address(selector: PropertySelector, scope: PropertyScope) -> PropertyAddress {
    PropertyAddress {
        selector,
        scope,
        element: ELEMENT_MAIN,
    }
}
