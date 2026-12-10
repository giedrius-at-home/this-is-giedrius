//! Two threads, two counters, nothing shared. Unless the counters are
//! neighbours in memory.
//!
//! ```text
//! cargo run --release --bin false_sharing
//! ```
//!
//! Lesson: SIMD, cores, false sharing and NUMA.

use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use bits_lab::{best_of, ns_each};

const INCREMENTS: u64 = 20_000_000;
const REPEATS: u32 = 5;

/// Two counters side by side: 16 bytes. `align(64)` starts the pair on a
/// 64-byte boundary, so both are sure to lie in the same cache line.
#[repr(align(64))]
struct Adjacent {
    a: AtomicU64,
    b: AtomicU64,
}

/// A counter that takes 128 bytes for itself: 8 of counter and 120 of
/// nothing. Two of these can never be in one line, whether the machine's
/// lines are 64 bytes or 128.
#[repr(align(128))]
struct Padded(AtomicU64);

struct Apart {
    a: Padded,
    b: Padded,
}

/// Counts `a` up on one thread and `b` up on another, at the same time.
fn count_both(a: &AtomicU64, b: &AtomicU64) {
    thread::scope(|scope| {
        for counter in [a, b] {
            scope.spawn(move || {
                for _ in 0..INCREMENTS {
                    counter.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
}

/// How many bytes lie between the two counters.
fn distance(a: &AtomicU64, b: &AtomicU64) -> usize {
    (std::ptr::from_ref(b) as usize).abs_diff(std::ptr::from_ref(a) as usize)
}

fn main() {
    let adjacent = Adjacent {
        a: AtomicU64::new(0),
        b: AtomicU64::new(0),
    };
    let apart = Apart {
        a: Padded(AtomicU64::new(0)),
        b: Padded(AtomicU64::new(0)),
    };
    let cores = thread::available_parallelism().map_or(1, usize::from);

    println!(
        "Two threads, each adding 1 to its own counter {INCREMENTS} times, best of {REPEATS} runs."
    );
    println!("This machine offers {cores} core(s) to the program.");
    println!();

    let (together, ()) = best_of(REPEATS, || count_both(&adjacent.a, &adjacent.b));
    let (padded, ()) = best_of(REPEATS, || count_both(&apart.a.0, &apart.b.0));

    // Every increment arrived both times: the program is correct either
    // way. Only the time differs.
    let expected = u64::from(REPEATS) * INCREMENTS;
    for counter in [&adjacent.a, &adjacent.b, &apart.a.0, &apart.b.0] {
        assert_eq!(counter.load(Ordering::Relaxed), expected);
    }

    println!(
        "  adjacent ({:3} bytes apart)  {:7.1} ms   {:5.2} ns for each add",
        distance(&adjacent.a, &adjacent.b),
        together.as_secs_f64() * 1e3,
        ns_each(together, INCREMENTS),
    );
    println!(
        "  padded   ({:3} bytes apart)  {:7.1} ms   {:5.2} ns for each add",
        distance(&apart.a.0, &apart.b.0),
        padded.as_secs_f64() * 1e3,
        ns_each(padded, INCREMENTS),
    );
    let ratio = together.as_secs_f64() / padded.as_secs_f64();
    println!("  adjacent takes {ratio:.1} times as long");
    println!();
    println!(
        "The threads never touch each other's counter. But a core must own the whole\n\
         cache line to write any byte of it, so the adjacent counters pull one line\n\
         back and forth between the two cores on almost every add."
    );
    if cores < 2 {
        println!(
            "With a single core the threads take turns and the line never moves, so\n\
             expect no difference here."
        );
    } else if ratio < 1.2 {
        println!(
            "The two times are about equal here. Most likely the machine was busy and\n\
             the threads took turns on one core, so the line had no need to move.\n\
             Try again when it is quiet."
        );
    }
}
