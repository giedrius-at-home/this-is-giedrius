//! One `if`, the same numbers, in a random order and sorted.
//!
//! ```text
//! cargo run --release --bin branches
//! cargo run --release --bin branches -- shuffled   # the branchy loop only
//! ```
//!
//! Lesson: pipelines and branch prediction.

use std::hint::black_box;

use bits_lab::{Rng, best_of, ns_each};

const COUNT: usize = 1 << 18; // 262 144 bytes: small enough to stay in cache
const PASSES: usize = 100;
const REPEATS: u32 = 5;
const THRESHOLD: u8 = 128; // half of all bytes are at or above it

/// The sum of the bytes at or above the threshold, with a real branch.
///
/// Left alone, the compiler would turn this `if` into arithmetic with no
/// jump in it (see `plain_if`). The `black_box` inside the `if` stops that:
/// the compiler may not run a `black_box` it was not asked to run, so it
/// has to jump over it when the test fails. The processor must then guess,
/// for every byte, which way the jump goes.
fn branchy(data: &[u8]) -> u64 {
    let mut sum = 0u64;
    for &x in data {
        if x >= THRESHOLD {
            sum += u64::from(black_box(x));
        }
    }
    sum
}

/// The same loop as anyone would write it. The compiler is free to remove
/// the branch, and usually does.
fn plain_if(data: &[u8]) -> u64 {
    let mut sum = 0u64;
    for &x in data {
        if x >= THRESHOLD {
            sum += u64::from(x);
        }
    }
    sum
}

/// No `if` at all: the test becomes a 0 or a 1, and every byte is added,
/// multiplied by it. There is nothing to guess.
fn branchless(data: &[u8]) -> u64 {
    let mut sum = 0u64;
    for &x in data {
        sum += u64::from(x) * u64::from(x >= THRESHOLD);
    }
    sum
}

/// A loop that sums the bytes at or above the threshold.
type SumOf = fn(&[u8]) -> u64;

/// Nanoseconds for each byte, over `PASSES` walks of `data`, and the sum.
fn time(sum_of: SumOf, data: &[u8]) -> (f64, u64) {
    let (best, sum) = best_of(REPEATS, || {
        let mut sum = 0u64;
        for _ in 0..PASSES {
            // `black_box` keeps the compiler from doing one walk and
            // reusing its answer for the other ninety-nine.
            sum += black_box(sum_of(black_box(data)));
        }
        sum
    });
    (ns_each(best, (PASSES * data.len()) as u64), sum)
}

/// Times one loop on both orders, prints the line, and returns how many
/// times as long the shuffled data took.
fn compare(name: &str, sum_of: SumOf, shuffled: &[u8], sorted: &[u8]) -> f64 {
    let (on_shuffled, sum) = time(sum_of, shuffled);
    let (on_sorted, same_sum) = time(sum_of, sorted);
    assert_eq!(sum, same_sum, "both orders hold the same bytes");
    println!("  {name:12} {on_shuffled:9.2}   {on_sorted:9.2}");
    on_shuffled / on_sorted
}

fn main() {
    // Random bytes, and the same bytes again in sorted order.
    let mut rng = Rng::new(2024);
    let shuffled: Vec<u8> = (0..COUNT).map(|_| rng.next_u8()).collect();
    let mut sorted = shuffled.clone();
    sorted.sort_unstable();

    println!(
        "Summing the bytes >= {THRESHOLD} among {COUNT}, {PASSES} times over, best of {REPEATS} runs."
    );

    // `branches shuffled` or `branches sorted` runs the branchy loop on
    // that order alone, so that a tool such as `perf stat` can count the
    // mispredictions of one case.
    if let Some(order) = std::env::args().nth(1) {
        let data = match order.as_str() {
            "shuffled" => &shuffled,
            "sorted" => &sorted,
            _ => {
                eprintln!("usage: branches [shuffled|sorted]");
                std::process::exit(2);
            }
        };
        let (ns, _) = time(branchy, data);
        println!("  branchy on {order} data  {ns:.2} ns for each byte");
        return;
    }

    println!();
    println!("                 shuffled      sorted     (ns for each byte)");
    let ratio = compare("branchy", branchy, &shuffled, &sorted);
    compare("plain if", plain_if, &shuffled, &sorted);
    compare("branchless", branchless, &shuffled, &sorted);

    println!();
    println!("Same bytes, same sum. Only their order differs.");
    println!("branchy: shuffled takes {ratio:.1} times as long as sorted.");
    if ratio > 1.5 {
        println!(
            "  In sorted data the branch goes one way for the first half and the other\n  \
             way for the rest, so the predictor is nearly always right. In shuffled\n  \
             data it is a coin toss, and about every second guess throws away the\n  \
             work the pipeline had already started."
        );
    } else {
        println!(
            "  The two times are about equal, so no branch was left to mispredict: this\n  \
             compiler turned even the `branchy` loop into arithmetic (a conditional\n  \
             select, or vector instructions). That is the lesson all the same: a\n  \
             branch that is not there cannot be guessed wrong."
        );
    }
    println!(
        "plain if, branchless: where the two columns agree, the loop has no branch\n  \
         left in it, and the order of the data no longer matters."
    );
}
