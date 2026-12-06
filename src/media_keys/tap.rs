use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, SyncSender};
use std::thread::{self, JoinHandle};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSEvent;
use objc2_core_graphics::CGEvent;

use crate::tray_anchor::{CGEventGetLocation, ClickPoint};

use super::policy::{self, Latch, Phase, Verdict};
use super::{QueuedAction, Shared, access};

type TapCallback =
    unsafe extern "C-unwind" fn(*mut c_void, u32, *mut c_void, *mut c_void) -> *mut c_void;
type ObserverCallback = unsafe extern "C" fn(*mut c_void, usize, *mut c_void);
type Ready = Result<(usize, usize), TapError>;

#[repr(C)]
struct ObserverContext {
    version: isize,
    info: *mut c_void,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        mask: u64,
        callback: TapCallback,
        user: *mut c_void,
    ) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    fn CGEventGetFlags(event: *mut c_void) -> u64;
    fn CGGetDisplaysWithPoint(
        point: ClickPoint,
        max: u32,
        displays: *mut u32,
        count: *mut u32,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFMachPortCreateRunLoopSource(
        allocator: *const c_void,
        port: *mut c_void,
        order: isize,
    ) -> *mut c_void;
    fn CFMachPortInvalidate(port: *mut c_void);
    fn CFRunLoopGetCurrent() -> *mut c_void;
    fn CFRunLoopRun();
    fn CFRunLoopStop(run_loop: *mut c_void);
    fn CFRunLoopAddSource(run_loop: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopSourceInvalidate(source: *mut c_void);
    fn CFRunLoopObserverCreate(
        allocator: *const c_void,
        activities: usize,
        repeats: u8,
        order: isize,
        callback: ObserverCallback,
        context: *mut ObserverContext,
    ) -> *mut c_void;
    fn CFRunLoopAddObserver(run_loop: *mut c_void, observer: *mut c_void, mode: *const c_void);
    fn CFRunLoopObserverInvalidate(observer: *mut c_void);
    fn CFRetain(value: *const c_void) -> *const c_void;
    fn CFRelease(value: *const c_void);
    static kCFRunLoopCommonModes: *const c_void;
}

const SESSION_TAP: u32 = 1;
const HEAD_INSERT: u32 = 0;
const ACTIVE: u32 = 0;
const SYSTEM_DEFINED: u32 = 14;
const RUN_LOOP_ENTRY: usize = 1;
const DISABLED_BY_TIMEOUT: u32 = 0xffff_fffe;
const DISABLED_BY_USER_INPUT: u32 = 0xffff_ffff;

pub enum TapError {
    NotTrusted,
    Create,
}

pub struct Tap {
    run_loop: *mut c_void,
    port: *mut c_void,
    thread: Option<JoinHandle<()>>,
}

struct Context {
    shared: Arc<Shared>,
    latch: Latch,
    revisions: [u64; 5],
    port: *mut c_void,
    ready: Option<SyncSender<Ready>>,
}

impl Tap {
    pub fn start(shared: Arc<Shared>) -> Result<Self, TapError> {
        let (ready, started) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("media-keys-tap".to_owned())
            .spawn(move || run(shared, ready))
            .map_err(|_| TapError::Create)?;
        match started.recv().unwrap_or(Err(TapError::Create)) {
            Ok((run_loop, port)) => Ok(Self {
                run_loop: run_loop as *mut c_void,
                port: port as *mut c_void,
                thread: Some(thread),
            }),
            Err(error) => {
                let _ = thread.join();
                Err(error)
            }
        }
    }

    pub fn enable(&self) {
        unsafe { CGEventTapEnable(self.port, true) };
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        unsafe {
            CGEventTapEnable(self.port, false);
            CFRunLoopStop(self.run_loop);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        unsafe {
            CFRelease(self.port);
            CFRelease(self.run_loop);
        }
    }
}

fn run(shared: Arc<Shared>, ready: SyncSender<Ready>) {
    let context = Box::into_raw(Box::new(Context {
        shared,
        latch: Latch::default(),
        revisions: [0; 5],
        port: ptr::null_mut(),
        ready: Some(ready),
    }));
    unsafe {
        let port = CGEventTapCreate(
            SESSION_TAP,
            HEAD_INSERT,
            ACTIVE,
            1 << SYSTEM_DEFINED,
            event_tapped,
            context.cast(),
        );
        if port.is_null() {
            if let Some(ready) = (*context).ready.take() {
                let _ = ready.send(Err(if access::trusted() {
                    TapError::Create
                } else {
                    TapError::NotTrusted
                }));
            }
            drop(Box::from_raw(context));
            return;
        }
        (*context).port = port;
        let source = CFMachPortCreateRunLoopSource(ptr::null(), port, 0);
        if !source.is_null() {
            run_source(source, context.cast());
            CFRunLoopSourceInvalidate(source);
            CFRelease(source);
        }
        CFMachPortInvalidate(port);
        CFRelease(port);
        drop(Box::from_raw(context));
    }
}

unsafe fn run_source(source: *mut c_void, data: *mut c_void) {
    let mut observer_context = ObserverContext {
        version: 0,
        info: data,
        retain: ptr::null(),
        release: ptr::null(),
        copy_description: ptr::null(),
    };
    unsafe {
        let observer = CFRunLoopObserverCreate(
            ptr::null(),
            RUN_LOOP_ENTRY,
            0,
            0,
            run_loop_entered,
            &mut observer_context,
        );
        if observer.is_null() {
            return;
        }
        let run_loop = CFRunLoopGetCurrent();
        CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes);
        CFRunLoopAddObserver(run_loop, observer, kCFRunLoopCommonModes);
        CFRunLoopRun();
        CFRunLoopObserverInvalidate(observer);
        CFRelease(observer);
    }
}

unsafe extern "C" fn run_loop_entered(_: *mut c_void, _: usize, data: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let context = &mut *data.cast::<Context>();
        if let Some(ready) = context.ready.take() {
            // CFRunLoopStop needs an active invocation of CFRunLoopRun.
            let run_loop = CFRetain(CFRunLoopGetCurrent());
            let port = CFRetain(context.port);
            if ready.send(Ok((run_loop as usize, port as usize))).is_err() {
                CFRunLoopStop(run_loop.cast_mut());
                CFRelease(port);
                CFRelease(run_loop);
            }
        }
    }));
}

unsafe extern "C-unwind" fn event_tapped(
    _: *mut c_void,
    kind: u32,
    event: *mut c_void,
    data: *mut c_void,
) -> *mut c_void {
    let context = unsafe { &mut *data.cast::<Context>() };
    match catch_unwind(AssertUnwindSafe(|| context.event(kind, event))) {
        Ok(result) => result,
        Err(_) => {
            context.shared.poisoned.store(true, Ordering::Release);
            context.shared.wake();
            event
        }
    }
}

impl Context {
    fn event(&mut self, kind: u32, event: *mut c_void) -> *mut c_void {
        match kind {
            DISABLED_BY_TIMEOUT => {
                if !self.shared.poisoned.load(Ordering::Acquire) {
                    unsafe { CGEventTapEnable(self.port, true) };
                }
                return event;
            }
            DISABLED_BY_USER_INPUT => {
                self.shared.tap_disabled.store(true, Ordering::Release);
                self.shared.disarm();
                self.shared.wake();
                return event;
            }
            SYSTEM_DEFINED if !event.is_null() && !self.shared.poisoned.load(Ordering::Acquire) => {
            }
            _ => return event,
        }
        let decoded = autoreleasepool(|_| {
            let event = unsafe { &*event.cast::<CGEvent>() };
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
            step = policy::modifiers(unsafe { CGEventGetFlags(event) });
            if step.is_some() && key.is_brightness() {
                match cursor_display(event) {
                    Ok(display) => cursor = display,
                    Err(()) => step = None,
                }
            }
            gate = self.shared.gate.try_read().ok();
        }
        let armed = gate
            .as_deref()
            .and_then(Option::as_ref)
            .filter(|state| self.shared.is_current(state));
        if let Some(state) = armed {
            self.revisions[index] = state.revision;
        }
        let verdict = policy::decide(
            key,
            phase,
            step,
            cursor,
            armed.map(|state| &state.gate),
            self.shared.reconfiguring.load(Ordering::Acquire),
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
                if self.shared.actions.try_send(queued).is_ok() {
                    self.shared.wake();
                    ptr::null_mut()
                } else {
                    if phase == Phase::Down {
                        self.latch.pass(key);
                    }
                    event
                }
            }
        }
    }
}

fn cursor_display(event: *mut c_void) -> Result<Option<u32>, ()> {
    let mut displays = [0; 2];
    let mut count = 0;
    let status = unsafe {
        CGGetDisplaysWithPoint(
            CGEventGetLocation(event),
            2,
            displays.as_mut_ptr(),
            &mut count,
        )
    };
    match (status, count) {
        (0, 0) => Ok(None),
        (0, 1) => Ok(Some(displays[0])),
        _ => Err(()),
    }
}
