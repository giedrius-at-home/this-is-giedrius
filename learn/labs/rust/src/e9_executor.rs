//! Exercise 9: an executor written by hand.
//!
//! `Sleep` is a future written by hand: it is given. The work is
//! `block_on`, which runs one future to its end on the thread that calls
//! it. About fifteen lines, with nothing but `std`:
//!
//! 1. Pin the future to the stack (`std::pin::pin!`).
//! 2. Make a `Waker` that wakes this thread: a struct that holds
//!    `thread::current()` and implements `std::task::Wake` by calling
//!    `unpark` on it; then `Waker::from(Arc::new(...))`.
//! 3. Make a `Context` from the waker and loop: `poll` the future; return
//!    what `Ready` carries; on `Pending`, `thread::park()` until woken.
//!
//! ```text
//! cargo test --test e9
//! cargo run --bin polls
//! ```

use std::pin::Pin;
use std::task::{Context, Poll};
use std::thread;
use std::time::{Duration, Instant};

/// Runs `future` to its end on this thread and returns its output.
pub fn block_on<F: Future>(future: F) -> F::Output {
    drop(future);
    todo!("e9: poll the future, and park the thread while it is Pending")
}

/// A future that is ready `wait` after its first poll, and prints every
/// poll.
///
/// A runtime would ask the kernel for a timer. To stay within `std`, this
/// one starts a thread that sleeps and then wakes the task.
pub struct Sleep {
    name: &'static str,
    wait: Duration,
    /// When it is over: set by the first poll, which starts the timer.
    until: Option<Instant>,
    polls: u32,
}

impl Sleep {
    pub fn new(name: &'static str, wait: Duration) -> Self {
        Self {
            name,
            wait,
            until: None,
            polls: 0,
        }
    }
}

impl Future for Sleep {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        self.polls += 1;
        let (name, polls, wait) = (self.name, self.polls, self.wait);
        let now = Instant::now();
        match self.until {
            Some(until) if now >= until => {
                println!("  sleep {name}, poll {polls}: Ready");
                Poll::Ready(())
            }
            Some(_) => {
                println!("  sleep {name}, poll {polls}: Pending, the timer is still running");
                Poll::Pending
            }
            None => {
                println!("  sleep {name}, poll {polls}: Pending, a timer will wake the task");
                self.until = Some(now + wait);
                // The waker is how this future reaches the task that waits
                // for it: cloned here, carried to the timer thread, and
                // used when the time is up.
                let waker = cx.waker().clone();
                thread::spawn(move || {
                    thread::sleep(wait);
                    waker.wake();
                });
                Poll::Pending
            }
        }
    }
}
