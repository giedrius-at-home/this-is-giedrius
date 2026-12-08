//! Exercise 2: `Record` at its smallest. The work is in `src/e2_record.rs`.
//!
//! ```text
//! cargo test --test e2
//! ```

use std::mem::{align_of, size_of};

use rust_lab::e2_record::Record;

#[test]
fn the_record_has_no_padding() {
    assert_eq!(
        size_of::<Record>(),
        16,
        "the five fields hold 16 bytes between them: put them in an order that needs no padding"
    );
    assert_eq!(align_of::<Record>(), 8);
}

#[test]
fn every_field_is_still_there() {
    let record = Record {
        live: 1,
        offset: 4096,
        kind: 2,
        length: 512,
        check: 0xBEEF,
    };
    let fields: (u8, u64, u8, u32, u16) = (
        record.live,
        record.offset,
        record.kind,
        record.length,
        record.check,
    );
    assert_eq!(fields, (1, 4096, 2, 512, 0xBEEF));
}

/// Without `repr(C)` the compiler would reorder the fields by itself, and
/// the C program that reads the file would no longer agree with this one.
#[test]
fn the_layout_is_still_the_one_c_sees() {
    let source = include_str!("../src/e2_record.rs");
    assert!(
        source.contains("\n#[repr(C)]\n"),
        "keep #[repr(C)] on Record"
    );
}
