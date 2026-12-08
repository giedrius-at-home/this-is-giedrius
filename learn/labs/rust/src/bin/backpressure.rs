//! Exercise 8: watch a bounded channel hold its sender back.
//!
//! The producer sends ten items as fast as it can. The consumer takes an
//! item and then works on it for 100 ms. Every send that has returned and
//! every take is printed with the time it happened.
//!
//! ```text
//! cargo run --bin backpressure -- 3
//! cargo run --bin backpressure -- 0
//! cargo run --bin backpressure -- unbounded
//! ```
//!
//! The argument is the channel's bound: how many items it holds.

use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// A sending end with its type erased: the two kinds of channel have
/// different sender types, and the loop below should not care which it has.
type Send = Box<dyn Fn(u32)>;

fn channel(bound: &str) -> (Send, Receiver<u32>) {
    if bound == "unbounded" {
        let (sender, receiver) = mpsc::channel();
        let send = move |item| sender.send(item).expect("the consumer is there");
        (Box::new(send), receiver)
    } else {
        let bound = bound.parse().expect("a number, or the word unbounded");
        let (sender, receiver) = mpsc::sync_channel(bound);
        let send = move |item| sender.send(item).expect("the consumer is there");
        (Box::new(send), receiver)
    }
}

fn main() {
    let bound = std::env::args().nth(1).unwrap_or_else(|| "3".to_owned());
    let (send, receiver) = channel(&bound);
    println!("bound: {bound}");
    let start = Instant::now();
    let ms = move || start.elapsed().as_millis();

    let consumer = thread::spawn(move || {
        // The loop ends when the channel is empty and its sender is gone.
        for item in receiver {
            println!("{:>5} ms             took {item}", ms());
            thread::sleep(Duration::from_millis(100));
        }
    });

    for item in 0..10 {
        send(item);
        println!("{:>5} ms   sent {item}", ms());
    }
    // Dropping the sender closes the channel, and the consumer's loop ends.
    drop(send);
    consumer.join().expect("the consumer does not panic");
}
