use device_switcher_callback::{self as callback, Unregister};
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{
    CFDictionary, CFNotificationCenter, CFNotificationName, CFNotificationSuspensionBehavior,
    CFRetained, CFString, kCFBooleanTrue,
};
use std::ffi::c_void;
use std::process::Command;
use std::ptr;

pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

pub fn prompt() {
    unsafe {
        if let Some(value) = kCFBooleanTrue {
            let options = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[value]);
            AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
        }
    }
}

pub fn open_settings() -> Result<(), String> {
    Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .status()
        .map_err(|error| format!("Could not open Accessibility settings: {error}"))?
        .success()
        .then_some(())
        .ok_or_else(|| "Could not open Accessibility settings".to_owned())
}

type TrustCallback = Box<dyn Fn() + Send + Sync>;

pub struct TrustWatcher {
    _registration: callback::Registration<TrustCallback, DistributedObserver>,
}

struct DistributedObserver {
    center: CFRetained<CFNotificationCenter>,
    name: CFRetained<CFString>,
}

impl Unregister for DistributedObserver {
    fn unregister(self, info: *mut c_void) {
        unsafe {
            self.center
                .remove_observer(info, Some(&self.name), ptr::null())
        };
    }
}

impl TrustWatcher {
    pub fn new(on_change: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        let handler: TrustCallback = Box::new(on_change);
        let registration = callback::register(handler, |info| {
            let center = CFNotificationCenter::distributed_center().ok_or(())?;
            let name = CFString::from_str("com.apple.accessibility.api");
            unsafe {
                center.add_observer(
                    info,
                    Some(trust_changed),
                    Some(&name),
                    ptr::null(),
                    CFNotificationSuspensionBehavior::DeliverImmediately,
                )
            };
            Ok::<_, ()>(DistributedObserver { center, name })
        })
        .ok()?;
        Some(Self {
            _registration: registration,
        })
    }
}

unsafe extern "C-unwind" fn trust_changed(
    _: *mut CFNotificationCenter,
    info: *mut c_void,
    _: *const CFNotificationName,
    _: *const c_void,
    _: *const CFDictionary,
) {
    let _ = callback::dispatch(info, |handler: &TrustCallback| handler());
}
