//! What happens when a sum does not fit its type.
//!
//! Run it twice, because the last part differs:
//!
//! ```text
//! cargo run --bin overflow
//! cargo run --release --bin overflow
//! ```
//!
//! Lesson: negative numbers.

use std::hint::black_box;
use std::panic::catch_unwind;

fn main() {
    // `black_box` hides a value from the compiler. Without it the compiler
    // would see `127 + 1` in an `i8`, know it overflows, and refuse to
    // build. A real program meets these numbers only when it runs.
    let (a, b) = (black_box(127i8), black_box(1i8));
    println!("i8: {a} + {b}   (an i8 holds -128 to 127)");
    println!("  wrapping_add     {}", a.wrapping_add(b));
    println!("  checked_add      {:?}", a.checked_add(b));
    println!("  saturating_add   {}", a.saturating_add(b));
    println!("  overflowing_add  {:?}", a.overflowing_add(b));

    let (a, b) = (black_box(200u8), black_box(100u8));
    println!("u8: {a} + {b}   (a u8 holds 0 to 255)");
    println!("  wrapping_add     {}", a.wrapping_add(b));
    println!("  checked_add      {:?}", a.checked_add(b));
    println!("  saturating_add   {}", a.saturating_add(b));

    let (a, b) = (black_box(i32::MAX), black_box(1i32));
    println!("i32: {a} + {b}   (an i32 holds -2147483648 to 2147483647)");
    println!("  wrapping_add     {}", a.wrapping_add(b));
    println!("  checked_add      {:?}", a.checked_add(b));
    println!("  saturating_add   {}", a.saturating_add(b));

    // A sum that fits behaves the same with every method.
    let (a, b) = (black_box(100i8), black_box(27i8));
    println!("i8: {a} + {b}   (it fits)");
    println!("  wrapping_add     {}", a.wrapping_add(b));
    println!("  checked_add      {:?}", a.checked_add(b));

    // Now a plain `+`. A debug build checks every sum and panics when one
    // overflows; a release build leaves the check out and wraps.
    // `catch_unwind` lets the program carry on after the panic to report it.
    let build = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    println!();
    println!("Plain `+` on 127i8 + 1i8 in this {build} build:");
    let (a, b) = (black_box(127i8), black_box(1i8));
    match catch_unwind(|| a + b) {
        Ok(sum) => println!("  it wrapped without a word: {sum}"),
        Err(_) => println!("  it panicked (the message above), so the bug is found here"),
    }
}
