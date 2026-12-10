//! What the milestones' tests share: a generator of numbers that is the
//! same on every run, memory for a heap, a limit on how long a test may
//! take, and a few things to count with.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use std::alloc::Layout;
use std::panic;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// How many times to do something: `n` times, or `under_miri` times when
/// the tests run under Miri, which is some hundreds of times slower.
pub const fn times(n: usize, under_miri: usize) -> usize {
    if cfg!(miri) { under_miri } else { n }
}

/// Numbers that look random and are the same on every run (xorshift64*).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // A xorshift generator must not start at zero.
        Rng(seed.max(1))
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number from 0 up to, not including, `n`.
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 33) % n as u64) as usize
    }
}

/// Memory for a heap: `len` bytes that start on a multiple of 4096, so
/// that the offsets the tests expect do not depend on where the system
/// put the block. Given back when it is dropped.
pub struct Region {
    start: *mut u8,
    layout: Layout,
}

impl Region {
    pub fn new(len: usize) -> Region {
        let layout = Layout::from_size_align(len, 4096).expect("a layout for the region");
        assert!(len > 0, "a region has at least one byte");
        // SAFETY: the layout's size is not zero.
        let start = unsafe { std::alloc::alloc(layout) };
        assert!(!start.is_null(), "the system has {len} bytes for a test");
        Region { start, layout }
    }

    /// Its first byte.
    pub fn start(&self) -> *mut u8 {
        self.start
    }

    pub fn len(&self) -> usize {
        self.layout.size()
    }
}

impl Drop for Region {
    fn drop(&mut self) {
        // SAFETY: `start` came from `alloc` with this layout, and the
        // test that owns the region is done with the heap inside it.
        unsafe { std::alloc::dealloc(self.start, self.layout) };
    }
}

/// Run `body` on a thread of its own and answer what it returns, or fail
/// the test if it has not finished after `seconds`.
///
/// Concurrent code that is wrong often does not fail: it waits for ever.
/// This turns "the test hangs" into "the test fails and says where".
/// (The thread that hangs stays behind until the test program exits.)
pub fn within<T: Send + 'static>(
    seconds: u64,
    what: &str,
    body: impl FnOnce() -> T + Send + 'static,
) -> T {
    // Miri runs far slower and keeps a clock of its own.
    let seconds = if cfg!(miri) { seconds * 600 } else { seconds };
    let (done, result) = mpsc::channel();
    let runner = thread::spawn(move || {
        // If `body` panics, `done` is dropped unsent.
        let _ = done.send(body());
    });
    match result.recv_timeout(Duration::from_secs(seconds)) {
        Ok(value) => {
            runner.join().expect("the body has returned");
            value
        }
        Err(RecvTimeoutError::Timeout) => panic!(
            "{what} had not finished after {seconds} s: a deadlock, a wake-up that was lost, or a loop that cannot end"
        ),
        Err(RecvTimeoutError::Disconnected) => match runner.join() {
            // The body failed an assertion: fail the test with it.
            Err(payload) => panic::resume_unwind(payload),
            Ok(()) => unreachable!("the body returned and sent nothing"),
        },
    }
}

/// A gate that threads wait at until it is opened. Once open it stays
/// open. `Gate::shared()` makes one that several threads can hold.
pub struct Gate {
    open: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    pub fn shared() -> Arc<Gate> {
        Arc::new(Gate {
            open: Mutex::new(false),
            opened: Condvar::new(),
        })
    }

    pub fn open(&self) {
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.opened.notify_all();
    }

    /// Wait until the gate is open. Panics if nobody opens it for a long
    /// time, so that a thread never waits here for ever.
    pub fn wait(&self) {
        let limit = Duration::from_secs(if cfg!(miri) { 36_000 } else { 60 });
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let (open, _) = self
            .opened
            .wait_timeout_while(open, limit, |open| !*open)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(*open, "nobody opened the gate");
    }
}

/// A value that counts its own drops in a counter shared with the test.
/// A value dropped twice, or never, shows in the count.
pub struct Counted {
    pub id: usize,
    drops: Arc<AtomicUsize>,
}

impl Counted {
    pub fn new(id: usize, drops: &Arc<AtomicUsize>) -> Counted {
        Counted {
            id,
            drops: Arc::clone(drops),
        }
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}

/// Fails to **compile** when the type implements the trait.
///
/// `assert_not_impl!(Rc<u32>: Send)` compiles. If the type did implement
/// the trait, the compiler would find two ways to read the last line and
/// stop with "type annotations needed" at the place where the macro is
/// used. When you see that error, the comment above that use says which
/// promise your type has made and must not make.
#[allow(unused_macros)]
macro_rules! assert_not_impl {
    ($type:ty: $($bound:tt)+) => {{
        trait AmbiguousIfImpl<A> {
            fn check() {}
        }
        impl<T: ?Sized> AmbiguousIfImpl<()> for T {}
        #[allow(dead_code)]
        struct Implemented;
        impl<T: ?Sized + $($bound)+> AmbiguousIfImpl<Implemented> for T {}
        let _ = <$type as AmbiguousIfImpl<_>>::check;
    }};
}

/// Compiles only when the type implements the trait.
#[allow(unused_macros)]
macro_rules! assert_impl {
    ($type:ty: $($bound:tt)+) => {{
        fn check<T: ?Sized + $($bound)+>() {}
        check::<$type>();
    }};
}
