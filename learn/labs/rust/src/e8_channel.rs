//! Exercise 8: a fast producer, a slow consumer, and the queue between.
//!
//! `pipeline` sends `items` numbers from one thread to another and reports
//! how many were ever waiting at once: made by the producer and not yet
//! taken by the consumer. That count is the memory a real pipeline would
//! hold in batches.
//!
//! As it stands the channel has no bound, and `bound` is ignored. The work:
//! give the channel room for `bound` items and no more, so that the
//! producer is made to wait.
//!
//! ```text
//! cargo test --test e8
//! ```

use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// What one run of the pipeline showed.
#[derive(Debug)]
pub struct Flow {
    /// How many items the consumer took.
    pub received: usize,
    /// The most items that were ever made and not yet taken.
    pub high_water: usize,
}

/// Sends `items` numbers through a channel to a consumer that needs 50 µs
/// for each.
pub fn pipeline(items: usize, bound: usize) -> Flow {
    let _ = bound;
    let (sender, receiver) = mpsc::channel::<usize>();
    // Counters that are only reported: `Relaxed` is enough.
    let waiting = AtomicUsize::new(0);
    let high_water = AtomicUsize::new(0);
    let mut received = 0;

    thread::scope(|scope| {
        let (waiting, high_water) = (&waiting, &high_water);
        // The producer owns the sender: when it has sent everything the
        // sender is dropped, and that closes the channel.
        scope.spawn(move || {
            for item in 0..items {
                let now = waiting.fetch_add(1, Relaxed) + 1;
                high_water.fetch_max(now, Relaxed);
                sender.send(item).expect("the consumer is still there");
            }
        });
        // The consumer, on this thread, until the channel is closed.
        for _item in receiver {
            waiting.fetch_sub(1, Relaxed);
            thread::sleep(Duration::from_micros(50));
            received += 1;
        }
    });

    Flow {
        received,
        high_water: high_water.into_inner(),
    }
}
