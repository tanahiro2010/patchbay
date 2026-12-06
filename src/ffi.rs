use std::ffi::c_void;

use device_switcher_types::ClickPoint;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub(crate) fn CGEventGetLocation(event: *const c_void) -> ClickPoint;
}
