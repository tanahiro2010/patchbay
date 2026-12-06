#![forbid(unsafe_code)]

use std::any::Any;
use std::collections::HashMap;
use std::ffi::c_void;
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

type Context = Arc<dyn Any + Send + Sync>;

static CONTEXTS: LazyLock<Mutex<HashMap<NonZeroUsize, Context>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT: AtomicUsize = AtomicUsize::new(1);

struct Entry(NonZeroUsize);

impl Entry {
    fn insert(context: Context) -> Self {
        let id = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .expect("callback tokens exhausted");
        let token = NonZeroUsize::new(id).unwrap();
        CONTEXTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(token, context);
        Self(token)
    }

    fn user_info(&self) -> *mut c_void {
        ptr::without_provenance_mut(self.0.get())
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        let removed = CONTEXTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
        drop(removed);
    }
}

/// A native subscription that can stop future deliveries to its context.
pub trait Unregister {
    /// Stop new deliveries. Callbacks already in flight may still dispatch the token.
    fn unregister(self, user_info: *mut c_void);
}

/// Keeps the context available until the native subscription has been removed.
pub struct Registration<T, H: Unregister> {
    entry: Entry,
    context: Arc<T>,
    handle: Option<H>,
}

impl<T, H: Unregister> Registration<T, H> {
    /// Borrow the context shared with in-flight deliveries.
    pub fn context(&self) -> &T {
        &self.context
    }

    /// Return the opaque token to pass to the native API.
    pub fn user_info(&self) -> *mut c_void {
        self.entry.user_info()
    }
}

impl<T, H: Unregister> Drop for Registration<T, H> {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.unregister(self.user_info());
        }
    }
}

/// Publish the context before subscribing so synchronous callbacks can use it.
/// On error the closure must have undone any partial native registrations.
pub fn register<T: Send + Sync + 'static, H: Unregister, E>(
    context: T,
    subscribe: impl FnOnce(*mut c_void) -> Result<H, E>,
) -> Result<Registration<T, H>, E> {
    register_with_context(context, |registration| subscribe(registration.user_info()))
}

/// Like [`register`], with access to the context so setup can store handles returned
/// by the native API before scheduling delivery.
pub fn register_with_context<T: Send + Sync + 'static, H: Unregister, E>(
    context: T,
    subscribe: impl FnOnce(&Registration<T, H>) -> Result<H, E>,
) -> Result<Registration<T, H>, E> {
    let context = Arc::new(context);
    let mut registration = Registration {
        entry: Entry::insert(context.clone()),
        context,
        handle: None,
    };
    registration.handle = Some(subscribe(&registration)?);
    Ok(registration)
}

/// The callback could not complete.
#[derive(Debug, Eq, PartialEq)]
pub enum Missed {
    /// The token is absent or belongs to a different context type.
    Unregistered,
    /// The callback panicked.
    Panicked,
}

/// Run a callback without holding the registry lock. Keep all potentially
/// panicking callback work inside the closure to protect the native caller.
pub fn dispatch<T: Send + Sync + 'static, R>(
    user_info: *mut c_void,
    callback: impl FnOnce(&T) -> R,
) -> Result<R, Missed> {
    let token = NonZeroUsize::new(user_info.addr()).ok_or(Missed::Unregistered)?;
    let result = catch_unwind(AssertUnwindSafe(move || {
        let context = CONTEXTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&token)
            .cloned()
            .ok_or(Missed::Unregistered)?;
        Ok(callback(
            context.downcast_ref().ok_or(Missed::Unregistered)?,
        ))
    }));
    match result {
        Ok(delivery) => delivery,
        Err(payload) => {
            // A custom panic payload can itself panic in Drop at the FFI boundary.
            if let Err(second) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
                std::mem::forget(second);
            }
            Err(Missed::Panicked)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::HashSet;
    use std::sync::Barrier;
    use std::thread;

    struct Remove<F>(F);

    impl<F: FnOnce(*mut c_void)> Unregister for Remove<F> {
        fn unregister(self, info: *mut c_void) {
            (self.0)(info);
        }
    }

    fn subscription() -> Registration<u32, impl Unregister> {
        register(42, |_| Ok::<_, ()>(Remove(|_| {}))).unwrap()
    }

    #[test]
    fn delivery_and_removal_order() {
        let removals = Cell::new(0);
        let reg = register_with_context(42u32, |registration| {
            let info = registration.user_info();
            assert_eq!(
                dispatch(info, |x: &u32| ptr::eq(x, registration.context())),
                Ok(true)
            );
            assert_eq!(dispatch(info, |x: &u32| x + 1), Ok(43));
            Ok::<_, ()>(Remove(|info| {
                assert_eq!(dispatch(info, |x: &u32| *x), Ok(42));
                removals.set(removals.get() + 1);
            }))
        })
        .unwrap();
        let info = reg.user_info();
        assert_eq!(dispatch(info, |_: &i32| ()), Err(Missed::Unregistered));
        assert_eq!(
            dispatch(ptr::null_mut(), |_: &u32| ()),
            Err(Missed::Unregistered)
        );
        assert_eq!(dispatch(info, |_: &u32| panic!()), Err(Missed::Panicked));
        drop(reg);
        assert_eq!(removals.get(), 1);
        assert_eq!(
            dispatch(info, |_: &u32| panic!()),
            Err(Missed::Unregistered)
        );
    }

    #[test]
    fn failed_subscription_discards_token() {
        let result = register((), Err::<Remove<fn(*mut c_void)>, _>);
        let info = result.err().unwrap();
        assert_eq!(
            dispatch(info, |(): &()| unreachable!()),
            Err(Missed::Unregistered)
        );
    }

    #[test]
    fn callback_can_remove_itself() {
        let reg = subscription();
        assert_eq!(
            dispatch(reg.user_info(), |x: &u32| {
                drop(reg);
                *x
            }),
            Ok(42)
        );
    }

    #[test]
    fn in_flight_delivery_survives_removal() {
        let reg = subscription();
        let token = reg.user_info().addr();
        let barrier = Barrier::new(2);
        thread::scope(|scope| {
            let delivery = scope.spawn(|| {
                dispatch(ptr::without_provenance_mut(token), |x: &u32| {
                    barrier.wait();
                    barrier.wait();
                    *x
                })
            });
            barrier.wait();
            drop(reg);
            for _ in 0..100 {
                assert_eq!(
                    dispatch(ptr::without_provenance_mut(token), |_: &u32| panic!()),
                    Err(Missed::Unregistered)
                );
            }
            barrier.wait();
            assert_eq!(delivery.join().unwrap(), Ok(42));
        });
    }

    #[test]
    fn expired_tokens_are_never_reissued() {
        let tokens: HashSet<_> = (0..10_000).map(|_| subscription().user_info()).collect();
        assert_eq!(tokens.len(), 10_000);
    }
}
