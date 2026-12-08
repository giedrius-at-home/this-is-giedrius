//! Exercise 9: `block_on`. The work is in `src/e9_executor.rs`.
//!
//! ```text
//! cargo test --test e9
//! ```
//!
//! Each test runs `block_on` on a thread of its own and gives it five
//! seconds, so an executor that sleeps for ever fails here and does not
//! hang the run.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc;
use std::task::{Context, Poll};
use std::thread;
use std::time::{Duration, Instant};

use rust_lab::e9_executor::{Sleep, block_on};

/// What `work` returns, if it returns within five seconds.
fn within_5s<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || sender.send(work()));
    receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("block_on panicked, or never returned: was a wake-up lost?")
}

/// Counts the polls of the future inside it.
struct Counted<F> {
    inner: Pin<Box<F>>,
    polls: Arc<AtomicU32>,
}

impl<F: Future> Future for Counted<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        self.polls.fetch_add(1, Relaxed);
        self.inner.as_mut().poll(cx)
    }
}

/// Pending once, and it asks to be polled again before it returns.
struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            return Poll::Ready(());
        }
        self.0 = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

#[test]
fn a_ready_future_gives_its_value() {
    assert_eq!(within_5s(|| block_on(async { 1 + 2 })), 3);
}

#[test]
fn a_wake_before_the_park_is_not_lost() {
    within_5s(|| block_on(YieldOnce(false)));
}

#[test]
fn a_pending_future_is_waited_for_and_not_spun() {
    let polls = Arc::new(AtomicU32::new(0));
    let sleep = Counted {
        inner: Box::pin(Sleep::new("test", Duration::from_millis(100))),
        polls: Arc::clone(&polls),
    };
    let start = Instant::now();
    within_5s(|| block_on(sleep));
    assert!(start.elapsed() >= Duration::from_millis(100));
    // One poll to start the timer and one after the wake. A thread may
    // wake from `park` for no reason, so a few more are allowed, but a
    // loop that polls without parking makes thousands.
    let polls = polls.load(Relaxed);
    assert!(
        (2..=5).contains(&polls),
        "{polls} polls: park the thread between them"
    );
}

#[test]
fn two_waits_in_turn_take_both_times() {
    let start = Instant::now();
    let answer = within_5s(|| {
        block_on(async {
            Sleep::new("first", Duration::from_millis(50)).await;
            Sleep::new("second", Duration::from_millis(50)).await;
            7
        })
    });
    assert_eq!(answer, 7);
    assert!(start.elapsed() >= Duration::from_millis(100));
}
