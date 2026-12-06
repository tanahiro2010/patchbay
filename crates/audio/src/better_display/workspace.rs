use std::cell::Cell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration, NSString,
    ns_string,
};

use super::BUNDLE_ID;

/// Whether the workspace currently lists a running BetterDisplay app.
pub fn better_display_running() -> bool {
    autoreleasepool(|_| {
        let bundle_id = NSString::from_str(BUNDLE_ID);
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .any(|app| {
                app.bundleIdentifier()
                    .is_some_and(|id| id.isEqualToString(&bundle_id))
            })
    })
}

struct ObserverState {
    running: Cell<bool>,
    on_change: Box<dyn Fn()>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ObserverState]
    struct DeviceSwitcherBetterDisplayObserver;

    impl DeviceSwitcherBetterDisplayObserver {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn applications_changed(
            &self,
            _: Option<&NSString>,
            _: Option<&AnyObject>,
            _: Option<&AnyObject>,
            _: *mut c_void,
        ) {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                let state = self.ivars();
                let running = better_display_running();
                if state.running.replace(running) != running {
                    (state.on_change)();
                }
            }));
        }
    }
);

/// Observes changes to BetterDisplay's running state on the main thread.
pub struct BetterDisplayWatcher {
    workspace: Retained<NSWorkspace>,
    observer: Retained<DeviceSwitcherBetterDisplayObserver>,
}

impl BetterDisplayWatcher {
    /// Registers a callback for BetterDisplay launch and termination.
    pub fn new(mtm: MainThreadMarker, on_change: impl Fn() + 'static) -> Self {
        let workspace = NSWorkspace::sharedWorkspace();
        let observer = DeviceSwitcherBetterDisplayObserver::alloc(mtm).set_ivars(ObserverState {
            running: Cell::new(better_display_running()),
            on_change: Box::new(on_change),
        });
        let observer: Retained<DeviceSwitcherBetterDisplayObserver> =
            unsafe { msg_send![super(observer), init] };
        unsafe {
            workspace.addObserver_forKeyPath_options_context(
                &observer,
                ns_string!("runningApplications"),
                NSKeyValueObservingOptions::empty(),
                ptr::null_mut(),
            );
        }
        Self {
            workspace,
            observer,
        }
    }
}

impl Drop for BetterDisplayWatcher {
    fn drop(&mut self) {
        unsafe {
            self.workspace.removeObserver_forKeyPath_context(
                &self.observer,
                ns_string!("runningApplications"),
                ptr::null_mut(),
            );
        }
    }
}
