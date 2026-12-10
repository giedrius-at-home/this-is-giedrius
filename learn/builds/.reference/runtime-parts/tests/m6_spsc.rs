//! Milestone 6: a bounded ring between one producer and one consumer,
//! with atomics and no lock.
//!
//! Run with `cargo test --test m6_spsc`.
//!
//! These tests can show that a ring is wrong. They cannot show that it
//! is right: a wrong memory ordering may pass a million times on one
//! machine and fail on another. The README says how to run them under
//! Miri and ThreadSanitizer, which look at the orderings themselves.

#[macro_use]
mod common;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use common::{Counted, times, within};
use runtime_parts::queue::{CACHE_LINE, CachePadded, Consumer, Producer, spsc};

// Padding.

#[test]
fn a_padded_value_has_its_cache_lines_to_itself() {
    assert_eq!(CACHE_LINE, 128);
    assert_eq!(align_of::<CachePadded<u8>>(), 128);
    assert_eq!(size_of::<CachePadded<u8>>(), 128);
    assert_eq!(size_of::<CachePadded<AtomicUsize>>(), 128);
    assert_eq!(size_of::<CachePadded<[u8; 128]>>(), 128);
    assert_eq!(size_of::<CachePadded<[u8; 129]>>(), 256);

    // Two padded values that are neighbours never share a line.
    let pair = [CachePadded::new(1_u8), CachePadded::new(2_u8)];
    let first = (&raw const *pair[0]).addr();
    let second = (&raw const *pair[1]).addr();
    assert_eq!(second - first, 128);
    assert_eq!(first % 128, 0);
}

#[test]
fn a_padded_value_is_used_like_the_value() {
    let mut padded = CachePadded::new(vec![1, 2]);
    padded.push(3);
    assert_eq!(padded.len(), 3);
    assert_eq!(*padded, [1, 2, 3]);
    assert_eq!(padded.into_inner(), [1, 2, 3]);

    let counter = CachePadded::new(AtomicUsize::new(5));
    counter.fetch_add(1, Ordering::Relaxed);
    assert_eq!(counter.load(Ordering::Relaxed), 6);

    // Never called: it compiles only if `new` is a `const fn`.
    const fn _in_a_static() -> CachePadded<AtomicUsize> {
        CachePadded::new(AtomicUsize::new(0))
    }
}

// The ring on one thread.

#[test]
#[should_panic(expected = "at least one value")]
fn a_ring_of_no_capacity_is_refused() {
    let _ = spsc::<u8>(0);
}

#[test]
fn the_capacity_is_rounded_up_to_a_power_of_two() {
    for (asked, given) in [
        (1, 1),
        (2, 2),
        (3, 4),
        (4, 4),
        (5, 8),
        (100, 128),
        (1024, 1024),
    ] {
        let (producer, consumer) = spsc::<u32>(asked);
        assert_eq!(producer.capacity(), given, "a ring asked to hold {asked}");
        assert_eq!(consumer.capacity(), given);
    }
}

#[test]
fn values_come_out_in_the_order_they_went_in() {
    let (mut producer, mut consumer) = spsc(8);
    assert_eq!(consumer.pop(), None);
    for value in ["een", "twee", "drie"] {
        assert_eq!(producer.push(value.to_owned()), Ok(()));
    }
    assert_eq!(producer.len(), 3);
    assert_eq!(consumer.len(), 3);
    assert_eq!(consumer.pop().as_deref(), Some("een"));
    assert_eq!(producer.push("vier".to_owned()), Ok(()));
    assert_eq!(consumer.pop().as_deref(), Some("twee"));
    assert_eq!(consumer.pop().as_deref(), Some("drie"));
    assert_eq!(consumer.pop().as_deref(), Some("vier"));
    assert_eq!(consumer.pop(), None);
    assert_eq!(consumer.pop(), None, "an empty ring stays empty");
    assert!(producer.is_empty() && consumer.is_empty());
}

#[test]
fn a_ring_holds_exactly_its_capacity() {
    let (mut producer, mut consumer) = spsc(4);
    for value in 0..4 {
        assert_eq!(
            producer.push(value),
            Ok(()),
            "a ring of four holds four values, not three"
        );
    }
    assert_eq!(producer.len(), 4);
    assert!(!producer.is_empty());
    assert_eq!(producer.push(4), Err(4), "the fifth does not fit");
    assert_eq!(producer.push(5), Err(5));
    assert_eq!(producer.len(), 4, "a refused push changes nothing");

    assert_eq!(consumer.pop(), Some(0));
    assert_eq!(producer.push(6), Ok(()), "one out, one in");
    assert_eq!(producer.push(7), Err(7));
    assert_eq!(
        std::iter::from_fn(|| consumer.pop()).collect::<Vec<_>>(),
        [1, 2, 3, 6]
    );
}

#[test]
fn a_full_ring_gives_the_value_back() {
    let (mut producer, _consumer) = spsc(1);
    assert_eq!(producer.push(String::from("past")), Ok(()));
    let back = producer
        .push(String::from("past niet"))
        .expect_err("a ring of one is full");
    assert_eq!(
        back, "past niet",
        "the value comes back whole, to try again or to drop"
    );
}

#[test]
fn a_ring_of_one_slot_works() {
    let (mut producer, mut consumer) = spsc(1);
    for round in 0..100 {
        assert_eq!(consumer.pop(), None);
        assert_eq!(producer.push(round), Ok(()));
        assert_eq!(producer.push(-1), Err(-1));
        assert_eq!((producer.len(), consumer.len()), (1, 1));
        assert_eq!(consumer.pop(), Some(round));
    }
}

#[test]
fn the_ring_goes_round_many_times() {
    let (mut producer, mut consumer) = spsc(4);
    let mut next_in = 0_u32;
    let mut next_out = 0_u32;
    // Push between one and four, pop between one and four, for ever
    // crossing the end of the four slots at a different place.
    for round in 0..times(10_000, 200) {
        for _ in 0..1 + round % 4 {
            if producer.push(next_in).is_ok() {
                next_in += 1;
            }
        }
        assert!(producer.len() <= 4);
        for _ in 0..1 + (round / 4) % 4 {
            if let Some(value) = consumer.pop() {
                assert_eq!(
                    value, next_out,
                    "a value was lost, repeated or out of order"
                );
                next_out += 1;
            }
        }
        assert_eq!(consumer.len() as u32, next_in - next_out);
    }
    assert!(next_in > 100, "the ring went round many times");
    while let Some(value) = consumer.pop() {
        assert_eq!(value, next_out);
        next_out += 1;
    }
    assert_eq!(next_in, next_out);
}

#[test]
fn a_ring_of_values_without_size_counts_them() {
    let (mut producer, mut consumer) = spsc::<()>(2);
    assert_eq!(producer.push(()), Ok(()));
    assert_eq!(producer.push(()), Ok(()));
    assert_eq!(producer.push(()), Err(()));
    assert_eq!(consumer.pop(), Some(()));
    assert_eq!(consumer.pop(), Some(()));
    assert_eq!(consumer.pop(), None);
}

// Ownership.

#[test]
fn what_is_left_in_the_ring_is_dropped_with_it() {
    let drops = Arc::new(AtomicUsize::new(0));
    let (mut producer, mut consumer) = spsc(8);
    for id in 0..5 {
        assert!(producer.push(Counted::new(id, &drops)).is_ok());
    }
    assert_eq!(
        drops.load(Ordering::SeqCst),
        0,
        "a push moves the value in: no drop"
    );
    let first = consumer.pop().expect("five values are in the ring");
    assert_eq!(first.id, 0);
    assert_eq!(
        drops.load(Ordering::SeqCst),
        0,
        "a pop moves it out again: no drop"
    );
    drop(first);
    drop(consumer.pop());
    assert_eq!(drops.load(Ordering::SeqCst), 2);

    // The ring lives as long as either end does.
    drop(producer);
    assert_eq!(
        drops.load(Ordering::SeqCst),
        2,
        "the consumer can still take what is in the ring"
    );
    assert_eq!(consumer.pop().map(|value| value.id), Some(2));
    assert_eq!(drops.load(Ordering::SeqCst), 3);
    drop(consumer);
    assert_eq!(
        drops.load(Ordering::SeqCst),
        5,
        "the two values still in the ring are dropped with it, each once"
    );
}

#[test]
fn a_ring_that_wrapped_drops_the_right_slots() {
    let drops = Arc::new(AtomicUsize::new(0));
    let (mut producer, mut consumer) = spsc(4);
    // Go round one and a half times, so that the values left behind lie
    // across the end of the slots.
    for id in 0..6 {
        assert!(producer.push(Counted::new(id, &drops)).is_ok());
        if id < 3 {
            assert_eq!(consumer.pop().map(|value| value.id), Some(id));
        }
    }
    assert_eq!(drops.load(Ordering::SeqCst), 3);
    drop(consumer);
    drop(producer);
    assert_eq!(drops.load(Ordering::SeqCst), 6);

    // And a ring that was emptied drops nothing more.
    let (mut producer, mut consumer) = spsc(2);
    for id in 6..12 {
        assert!(producer.push(Counted::new(id, &drops)).is_ok());
        drop(consumer.pop());
    }
    drop((producer, consumer));
    assert_eq!(drops.load(Ordering::SeqCst), 12);
}

#[test]
fn each_end_moves_to_a_thread_when_the_values_can() {
    // An end is `Send` when `T: Send`. `T: Sync` is not asked for: a
    // value is moved through the ring and never shared.
    assert_impl!(Producer<u64>: Send);
    assert_impl!(Consumer<u64>: Send);
    assert_impl!(Producer<Cell<u8>>: Send);
    assert_impl!(Consumer<Cell<u8>>: Send);
    assert_impl!(Producer<Vec<String>>: Send);
    // If one of these lines stops compiling with "type annotations
    // needed", an `unsafe impl Send` of yours has no `T: Send` bound,
    // and an `Rc` could be handed to another thread through the ring.
    assert_not_impl!(Producer<Rc<u8>>: Send);
    assert_not_impl!(Consumer<Rc<u8>>: Send);
    // If one of these stops compiling, an end can be cloned, and two
    // producers could write the same slot.
    assert_not_impl!(Producer<u64>: Clone);
    assert_not_impl!(Consumer<u64>: Clone);
}

// Two threads.

/// A value of four words, each made from `n` in another way. A consumer
/// that reads a slot before the producer has finished writing it sees
/// words that do not belong together.
fn record(n: u64) -> [u64; 4] {
    [
        n,
        !n,
        n.wrapping_mul(0x9e37_79b9_7f4a_7c15),
        n ^ 0x5555_5555_5555_5555,
    ]
}

/// Send `count` records through a ring of `capacity` slots, and check
/// each one as it arrives.
fn stream(capacity: usize, count: u64) {
    let (mut producer, mut consumer) = spsc::<[u64; 4]>(capacity);
    let consuming = thread::spawn(move || {
        let mut sum = 0_u64;
        for expected in 0..count {
            let value = loop {
                match consumer.pop() {
                    Some(value) => break value,
                    // Empty: let the producer run.
                    None => thread::yield_now(),
                }
            };
            assert_eq!(
                value,
                record(expected),
                "record {expected} arrived torn, repeated, or out of order"
            );
            sum = sum.wrapping_add(value[0]);
        }
        assert_eq!(consumer.pop(), None, "more came out than went in");
        sum
    });
    for n in 0..count {
        let mut value = record(n);
        while let Err(back) = producer.push(value) {
            // Full: let the consumer run.
            value = back;
            thread::yield_now();
        }
    }
    let sum = consuming.join().expect("the consumer found a fault");
    assert_eq!(sum, count * (count - 1) / 2);
}

#[test]
fn a_stream_crosses_a_small_ring_intact() {
    within(60, "a stream through a ring of 8", || {
        stream(8, times(200_000, 300) as u64)
    });
}

#[test]
fn a_stream_crosses_a_large_ring_intact() {
    within(60, "a stream through a ring of 1024", || {
        stream(1024, times(200_000, 300) as u64)
    });
}

#[test]
fn a_stream_crosses_a_ring_of_one_slot_intact() {
    within(60, "a stream through a ring of 1", || {
        stream(1, times(20_000, 100) as u64)
    });
}

#[test]
fn values_that_own_memory_cross_the_ring_and_are_freed_once() {
    within(60, "boxed values through a ring", || {
        let count = times(50_000, 200);
        let drops = Arc::new(AtomicUsize::new(0));
        let (mut producer, mut consumer) = spsc::<(Box<usize>, Counted)>(16);
        let consuming = thread::spawn(move || {
            // The consumer stops short and leaves the last values in
            // the ring.
            for expected in 0..count - 10 {
                let (boxed, counted) = loop {
                    match consumer.pop() {
                        Some(value) => break value,
                        None => thread::yield_now(),
                    }
                };
                assert_eq!((*boxed, counted.id), (expected, expected));
            }
            consumer
        });
        for n in 0..count {
            let mut value = (Box::new(n), Counted::new(n, &drops));
            while let Err(back) = producer.push(value) {
                value = back;
                thread::yield_now();
            }
        }
        let consumer = consuming.join().expect("the consumer found a fault");
        assert_eq!(drops.load(Ordering::SeqCst), count - 10);
        assert_eq!(consumer.len(), 10);
        drop(producer);
        drop(consumer);
        assert_eq!(
            drops.load(Ordering::SeqCst),
            count,
            "a value was freed twice or never"
        );
    });
}
