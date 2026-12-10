//! Exercise 5: `as_u32s` made sound. The work is in `src/e5_view.rs`.
//!
//! ```text
//! cargo test --test e5
//! ```
//!
//! Every test checks the length of what comes back before it reads an
//! element, so the buggy version fails here without touching memory that
//! is not the buffer's.

use rust_lab::e5_view::as_u32s;

/// Sixteen bytes that start at an address divisible by 4.
#[repr(C, align(4))]
struct Aligned([u8; 16]);

const BUFFER: Aligned = Aligned([1, 0, 0, 0, 2, 0, 0, 0, 0, 1, 0, 0, 0xEF, 0xBE, 0xAD, 0xDE]);

#[test]
fn four_bytes_make_one_u32() {
    let buffer = BUFFER;
    let words = as_u32s(&buffer.0).expect("16 aligned bytes are four u32s");
    assert_eq!(words.len(), 4, "a u32 takes four of the bytes, not one");
    let expected = [
        u32::from_ne_bytes([1, 0, 0, 0]),
        u32::from_ne_bytes([2, 0, 0, 0]),
        u32::from_ne_bytes([0, 1, 0, 0]),
        u32::from_ne_bytes([0xEF, 0xBE, 0xAD, 0xDE]),
    ];
    assert_eq!(words, expected);
}

#[test]
fn nothing_is_copied() {
    let buffer = BUFFER;
    let words = as_u32s(&buffer.0).expect("16 aligned bytes are four u32s");
    assert_eq!(words.as_ptr() as usize, buffer.0.as_ptr() as usize);
}

#[test]
fn bytes_at_an_odd_address_are_refused() {
    let buffer = BUFFER;
    // Twelve bytes, starting one byte after an address divisible by 4.
    let shifted = &buffer.0[1..13];
    assert!(
        as_u32s(shifted).is_none(),
        "a u32 may not start at an address that is not a multiple of 4"
    );
}

#[test]
fn left_over_bytes_are_refused() {
    let buffer = BUFFER;
    assert!(
        as_u32s(&buffer.0[..14]).is_none(),
        "14 bytes are three u32s and two bytes over"
    );
}

#[test]
fn no_bytes_are_no_values() {
    let buffer = BUFFER;
    let words = as_u32s(&buffer.0[..0]).expect("nothing is a fine slice of nothing");
    assert!(words.is_empty());
}
