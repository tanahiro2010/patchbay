use std::ffi::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::ptr;

type NotificationCallback =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void, *const c_void, *const c_void);

#[repr(C)]
struct DictionaryKeyCallbacks {
    version: isize,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
    equal: *const c_void,
    hash: *const c_void,
}

#[repr(C)]
struct DictionaryValueCallbacks {
    version: isize,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
    equal: *const c_void,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    static kAXTrustedCheckOptionPrompt: *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        count: isize,
        key_callbacks: *const DictionaryKeyCallbacks,
        value_callbacks: *const DictionaryValueCallbacks,
    ) -> *const c_void;
    fn CFStringCreateWithCString(
        allocator: *const c_void,
        string: *const c_char,
        encoding: u32,
    ) -> *const c_void;
    fn CFNotificationCenterGetDistributedCenter() -> *mut c_void;
    fn CFNotificationCenterAddObserver(
        center: *mut c_void,
        observer: *const c_void,
        callback: NotificationCallback,
        name: *const c_void,
        object: *const c_void,
        suspension_behavior: isize,
    );
    fn CFNotificationCenterRemoveObserver(
        center: *mut c_void,
        observer: *const c_void,
        name: *const c_void,
        object: *const c_void,
    );
    fn CFRelease(value: *const c_void);
    static kCFBooleanTrue: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: DictionaryKeyCallbacks;
    static kCFTypeDictionaryValueCallBacks: DictionaryValueCallbacks;
}

pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

pub fn prompt() {
    unsafe {
        let options = CFDictionaryCreate(
            ptr::null(),
            &raw const kAXTrustedCheckOptionPrompt,
            &raw const kCFBooleanTrue,
            1,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        );
        if !options.is_null() {
            AXIsProcessTrustedWithOptions(options);
            CFRelease(options);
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

type TrustCallback = Box<dyn Fn()>;

pub struct TrustWatcher {
    center: *mut c_void,
    name: *const c_void,
    callback: Box<TrustCallback>,
}

impl TrustWatcher {
    pub fn new(on_change: impl Fn() + 'static) -> Option<Self> {
        const UTF8_ENCODING: u32 = 0x0800_0100;
        const DELIVER_IMMEDIATELY: isize = 4;
        unsafe {
            let center = CFNotificationCenterGetDistributedCenter();
            if center.is_null() {
                return None;
            }
            let name = CFStringCreateWithCString(
                ptr::null(),
                c"com.apple.accessibility.api".as_ptr(),
                UTF8_ENCODING,
            );
            if name.is_null() {
                return None;
            }
            let watcher = Self {
                center,
                name,
                callback: Box::new(Box::new(on_change)),
            };
            CFNotificationCenterAddObserver(
                center,
                ptr::from_ref(watcher.callback.as_ref()).cast(),
                trust_changed,
                name,
                ptr::null(),
                DELIVER_IMMEDIATELY,
            );
            Some(watcher)
        }
    }
}

impl Drop for TrustWatcher {
    fn drop(&mut self) {
        unsafe {
            CFNotificationCenterRemoveObserver(
                self.center,
                ptr::from_ref(self.callback.as_ref()).cast(),
                self.name,
                ptr::null(),
            );
            CFRelease(self.name);
        }
    }
}

unsafe extern "C" fn trust_changed(
    _: *mut c_void,
    observer: *mut c_void,
    _: *const c_void,
    _: *const c_void,
    _: *const c_void,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let callback = unsafe { &*observer.cast::<TrustCallback>() };
        callback();
    }));
}
