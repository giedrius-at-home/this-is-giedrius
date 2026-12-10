//! Exercise 9: one task with two waits, run by your `block_on`.
//!
//! ```text
//! cargo run --bin polls
//! ```
//!
//! Before you run it, work out how often `block_on` polls the task, and
//! how often each `Sleep` is polled.

use std::time::{Duration, Instant};

use rust_lab::e9_executor::{Sleep, block_on};

fn main() {
    let start = Instant::now();
    let answer = block_on(async {
        println!("task: started");
        Sleep::new("a", Duration::from_millis(200)).await;
        println!("task: a is over");
        Sleep::new("b", Duration::from_millis(200)).await;
        println!("task: b is over");
        42
    });
    let ms = start.elapsed().as_millis();
    println!("block_on returned {answer} after {ms} ms");
}
