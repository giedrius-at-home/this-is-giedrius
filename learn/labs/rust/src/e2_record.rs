//! Exercise 2: a struct to shrink.
//!
//! `Record` is one entry of an index file that a C program also reads, so
//! it is `#[repr(C)]`: the fields lie in memory in the order written here,
//! and the compiler may not move them.
//!
//! Work out its size on paper, then run `cargo run --bin sizes` to see it
//! and the offset of each field. Then make it as small as it can be: keep
//! `#[repr(C)]`, keep every field and its type, and change only the order.
//!
//! ```text
//! cargo test --test e2
//! ```

/// One entry of the index.
#[repr(C)]
#[derive(Debug, Default, PartialEq)]
pub struct Record {
    /// Whether the entry is in use.
    pub live: u8,
    /// Where the entry's data starts in the file.
    pub offset: u64,
    /// What kind of data it is.
    pub kind: u8,
    /// How many bytes of data there are.
    pub length: u32,
    /// A check on the entry itself.
    pub check: u16,
}
