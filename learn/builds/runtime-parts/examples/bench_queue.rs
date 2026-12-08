//! How many values a second cross your queues, beside the standard ones?
//! Run it with
//!
//! ```text
//! cargo run --release --example bench_queue
//! cargo run --release --example bench_queue -- 5000000
//! ```
//!
//! The number is how many values to send through each queue. Without
//! `--release` the figures mean nothing.
//!
//! Every queue has 1024 slots and carries `u64`s. A thread that finds a
//! queue full or empty tries again, a hundred times at once and from
//! then on with a yield between the tries; the channel of the standard
//! library sleeps instead, as it is built to.
//!
//! It needs milestone 6, and milestone 7 for the lines about your `Mpmc`,
//! which come last. On a machine with two cores, four threads take
//! turns: the lines for two producers and two consumers then say more
//! about the scheduler than about the queue.

use std::collections::VecDeque;
use std::hint;
use std::sync::Mutex;
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use runtime_parts::queue::{Mpmc, spsc};

const SLOTS: usize = 1024;
/// Each measurement is repeated and the best one kept.
const REPEATS: usize = 3;
/// Tells a consumer that nothing more will come.
const END: u64 = u64::MAX;

/// What a thread does while a queue is full or empty: try again at once
/// for a while, in case the other side is running on another core, then
/// give the core away between tries, in case it is not.
struct Patience(u32);

impl Patience {
    fn wait(&mut self) {
        if self.0 < 100 {
            self.0 += 1;
            hint::spin_loop();
        } else {
            thread::yield_now();
        }
    }
}

/// A queue that several threads can push to and pop from.
trait Queue: Sync {
    fn push(&self, value: u64) -> Result<(), u64>;
    fn pop(&self) -> Option<u64>;

    /// Push, trying again for as long as the queue is full.
    fn send(&self, mut value: u64) {
        let mut patience = Patience(0);
        while let Err(back) = self.push(value) {
            value = back;
            patience.wait();
        }
    }
}

impl Queue for Mpmc<u64> {
    fn push(&self, value: u64) -> Result<(), u64> {
        Mpmc::push(self, value)
    }

    fn pop(&self) -> Option<u64> {
        Mpmc::pop(self)
    }
}

/// The queue everybody writes first: a `VecDeque` behind a `Mutex`.
struct Locked(Mutex<VecDeque<u64>>);

impl Queue for Locked {
    fn push(&self, value: u64) -> Result<(), u64> {
        let mut queue = self.0.lock().expect("no thread panics with the lock");
        if queue.len() == SLOTS {
            return Err(value);
        }
        queue.push_back(value);
        Ok(())
    }

    fn pop(&self) -> Option<u64> {
        self.0
            .lock()
            .expect("no thread panics with the lock")
            .pop_front()
    }
}

/// Send the numbers 1 to `count` through `queue`, shared out among the
/// producers, and answer the values that crossed each second.
fn exchange(queue: &impl Queue, producers: u64, consumers: u64, count: u64) -> f64 {
    let start = Instant::now();
    let sum: u64 = thread::scope(|scope| {
        let consuming: Vec<_> = (0..consumers)
            .map(|_| {
                scope.spawn(move || {
                    let mut sum = 0_u64;
                    let mut patience = Patience(0);
                    loop {
                        match queue.pop() {
                            Some(END) => break sum,
                            Some(value) => {
                                sum += value;
                                patience = Patience(0);
                            }
                            None => patience.wait(),
                        }
                    }
                })
            })
            .collect();
        let producing: Vec<_> = (0..producers)
            .map(|producer| {
                scope.spawn(move || {
                    // Producer p sends p + 1, p + 1 + producers, and so on.
                    for value in (producer + 1..=count).step_by(producers as usize) {
                        queue.send(value);
                    }
                })
            })
            .collect();
        for thread in producing {
            thread.join().expect("a producer does not panic");
        }
        for _ in 0..consumers {
            queue.send(END);
        }
        consuming
            .into_iter()
            .map(|thread| thread.join().expect("a consumer does not panic"))
            .sum()
    });
    let seconds = start.elapsed().as_secs_f64();
    assert_eq!(sum, count * (count + 1) / 2, "a value was lost or repeated");
    count as f64 / seconds
}

/// The numbers 1 to `count` through your ring.
fn ring(count: u64) -> f64 {
    let (mut producer, mut consumer) = spsc::<u64>(SLOTS);
    let start = Instant::now();
    let consuming = thread::spawn(move || {
        let mut sum = 0_u64;
        let mut patience = Patience(0);
        loop {
            match consumer.pop() {
                Some(END) => break sum,
                Some(value) => {
                    sum += value;
                    patience = Patience(0);
                }
                None => patience.wait(),
            }
        }
    });
    for value in (1..=count).chain([END]) {
        let mut value = value;
        let mut patience = Patience(0);
        while let Err(back) = producer.push(value) {
            value = back;
            patience.wait();
        }
    }
    let sum = consuming.join().expect("the consumer does not panic");
    let seconds = start.elapsed().as_secs_f64();
    assert_eq!(sum, count * (count + 1) / 2, "a value was lost or repeated");
    count as f64 / seconds
}

/// The numbers 1 to `count` through `std::sync::mpsc::sync_channel`.
fn channel(count: u64) -> f64 {
    let (sender, receiver) = mpsc::sync_channel::<u64>(SLOTS);
    let start = Instant::now();
    let consuming = thread::spawn(move || receiver.iter().sum::<u64>());
    for value in 1..=count {
        sender.send(value).expect("the consumer is listening");
    }
    drop(sender);
    let sum = consuming.join().expect("the consumer does not panic");
    let seconds = start.elapsed().as_secs_f64();
    assert_eq!(sum, count * (count + 1) / 2, "a value was lost or repeated");
    count as f64 / seconds
}

/// The best of a few runs, in millions of values a second.
fn best(mut run: impl FnMut() -> f64) -> f64 {
    (0..REPEATS).map(|_| run() / 1e6).fold(0.0, f64::max)
}

fn main() {
    let count = std::env::args().nth(1).map_or(2_000_000, |arg| {
        arg.parse::<u64>()
            .expect("the argument is a number of values")
    });
    println!("{count} values through {SLOTS} slots, the best of {REPEATS} runs each");
    let locked = || Locked(Mutex::new(VecDeque::with_capacity(SLOTS)));

    println!("one producer, one consumer");
    let yours = best(|| ring(count));
    println!("  your ring:            {yours:8.1} million values a second");
    let mutex = best(|| exchange(&locked(), 1, 1, count));
    println!("  Mutex<VecDeque>:      {mutex:8.1} million values a second");
    let std = best(|| channel(count));
    println!("  mpsc::sync_channel:   {std:8.1} million values a second");

    let yours = best(|| exchange(&Mpmc::new(SLOTS), 1, 1, count));
    println!("  your Mpmc:            {yours:8.1} million values a second");

    println!("two producers, two consumers");
    let mutex = best(|| exchange(&locked(), 2, 2, count));
    println!("  Mutex<VecDeque>:      {mutex:8.1} million values a second");
    let yours = best(|| exchange(&Mpmc::new(SLOTS), 2, 2, count));
    println!("  your Mpmc:            {yours:8.1} million values a second");
}
