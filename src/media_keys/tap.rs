use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::thread::{self, JoinHandle};

use device_switcher_callback::{self as callback, Missed, Unregister};
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSEvent, NSEventType};
use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, CFRunLoopActivity, CFRunLoopObserver,
    CFRunLoopObserverContext, CFRunLoopSource, kCFRunLoopCommonModes,
};
use objc2_core_graphics::{
    CGError, CGEvent, CGEventMask, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType, CGGetDisplaysWithPoint,
};

use super::{QueuedAction, Shared, access};
use device_switcher_core::media_keys::policy::{self, Latch, Phase, Verdict};

const SYSTEM_DEFINED: CGEventType = CGEventType(NSEventType::SystemDefined.0 as u32);

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C-unwind" {
    // Disabled-tap notifications may have a null event; the generated callback requires NonNull.
    fn CGEventTapCreate(
        tap: CGEventTapLocation,
        place: CGEventTapPlacement,
        options: CGEventTapOptions,
        mask: CGEventMask,
        callback: unsafe extern "C-unwind" fn(
            CGEventTapProxy,
            CGEventType,
            *mut CGEvent,
            *mut c_void,
        ) -> *mut CGEvent,
        info: *mut c_void,
    ) -> Option<NonNull<CFMachPort>>;
}

pub enum TapError {
    NotTrusted,
    Create,
}

#[derive(Clone)]
struct TapControl {
    run_loop: CFRetained<CFRunLoop>,
    port: CFRetained<CFMachPort>,
}

// The receiving thread only enables the event tap or stops its run loop.
unsafe impl Send for TapControl {}

type Ready = Result<TapControl, TapError>;

pub struct Tap {
    control: TapControl,
    thread: Option<JoinHandle<()>>,
}

struct Context {
    shared: Arc<Shared>,
    running: Mutex<Option<RunningTap>>,
}

struct RunningTap {
    control: TapControl,
    ready: Option<SyncSender<Ready>>,
    latch: Latch,
    revisions: [u64; 5],
}

impl Tap {
    pub fn start(shared: Arc<Shared>) -> Result<Self, TapError> {
        let (ready, started) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("media-keys-tap".to_owned())
            .spawn(move || run(shared, ready))
            .map_err(|_| TapError::Create)?;
        match started.recv().unwrap_or(Err(TapError::Create)) {
            Ok(control) => Ok(Self {
                control,
                thread: Some(thread),
            }),
            Err(error) => {
                let _ = thread.join();
                Err(error)
            }
        }
    }

    pub fn enable(&self) {
        CGEvent::tap_enable(&self.control.port, true);
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        CGEvent::tap_enable(&self.control.port, false);
        self.control.run_loop.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct EventTap {
    port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
    observer: CFRetained<CFRunLoopObserver>,
}

impl Unregister for EventTap {
    fn unregister(self, _: *mut c_void) {
        self.observer.invalidate();
        self.source.invalidate();
        self.port.invalidate();
    }
}

impl EventTap {
    fn install(info: *mut c_void) -> Result<Self, TapError> {
        let raw = unsafe {
            CGEventTapCreate(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                1 << SYSTEM_DEFINED.0,
                event_tapped,
                info,
            )
        };
        let port = unsafe {
            CFRetained::from_raw(raw.ok_or_else(|| {
                if access::trusted() {
                    TapError::Create
                } else {
                    TapError::NotTrusted
                }
            })?)
        };
        let Some(source) = CFMachPort::new_run_loop_source(None, Some(&port), 0) else {
            port.invalidate();
            return Err(TapError::Create);
        };
        let mut observer_context = CFRunLoopObserverContext {
            version: 0,
            info,
            retain: None,
            release: None,
            copyDescription: None,
        };
        let Some(observer) = (unsafe {
            CFRunLoopObserver::new(
                None,
                CFRunLoopActivity::Entry.bits(),
                false,
                0,
                Some(run_loop_entered),
                &mut observer_context,
            )
        }) else {
            source.invalidate();
            port.invalidate();
            return Err(TapError::Create);
        };
        Ok(Self {
            port,
            source,
            observer,
        })
    }
}

fn run(shared: Arc<Shared>, ready: SyncSender<Ready>) {
    let Some(run_loop) = CFRunLoop::current() else {
        return;
    };
    let context = Context {
        shared,
        running: Mutex::new(None),
    };
    let registration = callback::register_with_context(context, |registration| {
        let tap = EventTap::install(registration.user_info())?;
        let control = TapControl {
            run_loop: run_loop.clone(),
            port: tap.port.clone(),
        };
        *registration
            .context()
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(RunningTap {
            control,
            ready: Some(ready.clone()),
            latch: Latch::default(),
            revisions: [0; 5],
        });
        let mode = unsafe { kCFRunLoopCommonModes };
        run_loop.add_source(Some(&tap.source), mode);
        run_loop.add_observer(Some(&tap.observer), mode);
        Ok(tap)
    });
    match registration {
        Ok(_registration) => CFRunLoop::run(),
        Err(error) => {
            let _ = ready.send(Err(error));
        }
    }
}

unsafe extern "C-unwind" fn run_loop_entered(
    _: *mut CFRunLoopObserver,
    _: CFRunLoopActivity,
    info: *mut c_void,
) {
    let _ = callback::dispatch(info, |context: &Context| {
        let mut guard = context
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(state) = guard.as_mut()
            && let Some(ready) = state.ready.take()
        {
            // CFRunLoopStop needs an active invocation of CFRunLoopRun.
            if ready.send(Ok(state.control.clone())).is_err() {
                state.control.run_loop.stop();
            }
        }
    });
}

unsafe extern "C-unwind" fn event_tapped(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: *mut CGEvent,
    info: *mut c_void,
) -> *mut CGEvent {
    let delivery = callback::dispatch(info, |context: &Context| {
        let mut guard = match context.running.try_lock() {
            Ok(state) => state,
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
            Err(TryLockError::WouldBlock) => return event,
        };
        guard
            .as_mut()
            .map_or(event, |state| state.event(&context.shared, kind, event))
    });
    match delivery {
        Ok(result) => result,
        Err(Missed::Unregistered) => event,
        Err(Missed::Panicked) => {
            let _ = callback::dispatch(info, |context: &Context| {
                context.shared.poisoned.store(true, Ordering::Release);
                context.shared.wake();
            });
            event
        }
    }
}

impl RunningTap {
    fn event(&mut self, shared: &Shared, kind: CGEventType, event: *mut CGEvent) -> *mut CGEvent {
        match kind {
            CGEventType::TapDisabledByTimeout => {
                if !shared.poisoned.load(Ordering::Acquire) {
                    CGEvent::tap_enable(&self.control.port, true);
                }
                return event;
            }
            CGEventType::TapDisabledByUserInput => {
                shared.tap_disabled.store(true, Ordering::Release);
                shared.disarm();
                shared.wake();
                return event;
            }
            SYSTEM_DEFINED if !event.is_null() && !shared.poisoned.load(Ordering::Acquire) => {}
            _ => return event,
        }
        let decoded = autoreleasepool(|_| {
            let event = unsafe { &*event };
            let event = NSEvent::eventWithCGEvent(event)?;
            policy::decode(event.subtype().0, event.data1())
        });
        let Some((key, phase)) = decoded else {
            return event;
        };
        let mut step = None;
        let mut cursor = None;
        let mut gate = None;
        let index = key as usize;
        if phase == Phase::Down {
            step = policy::modifiers(CGEvent::flags(unsafe { event.as_ref() }).bits());
            if step.is_some() && key.is_brightness() {
                match cursor_display(event) {
                    Ok(display) => cursor = display,
                    Err(()) => step = None,
                }
            }
            gate = shared.gate.try_read().ok();
        }
        let armed = gate
            .as_deref()
            .and_then(Option::as_ref)
            .filter(|state| shared.is_current(state));
        if let Some(state) = armed {
            self.revisions[index] = state.revision;
        }
        let verdict = policy::decide(
            key,
            phase,
            step,
            cursor,
            armed.map(|state| &state.gate),
            shared.reconfiguring.load(Ordering::Acquire),
            &mut self.latch,
        );
        match verdict {
            Verdict::Pass => event,
            Verdict::Swallow => ptr::null_mut(),
            Verdict::Act(action) => {
                let queued = QueuedAction {
                    revision: self.revisions[index],
                    action,
                };
                if shared.actions.try_send(queued).is_ok() {
                    shared.wake();
                } else if phase == Phase::Down {
                    self.latch.pass(key);
                    return event;
                }
                ptr::null_mut()
            }
        }
    }
}

fn cursor_display(event: *mut CGEvent) -> Result<Option<u32>, ()> {
    let mut displays = [0; 2];
    let mut count = 0;
    let status = unsafe {
        CGGetDisplaysWithPoint(
            CGEvent::location(event.as_ref()),
            2,
            displays.as_mut_ptr(),
            &mut count,
        )
    };
    match (status, count) {
        (CGError::Success, 0) => Ok(None),
        (CGError::Success, 1) => Ok(Some(displays[0])),
        _ => Err(()),
    }
}
