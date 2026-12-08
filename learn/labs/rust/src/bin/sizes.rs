//! Exercise 2: the size and the alignment of a list of types, in bytes.
//!
//! Write down what you expect for every line before you run it:
//!
//! ```text
//! cargo run --bin sizes
//! ```

use std::fmt::Debug;
use std::mem::{align_of, offset_of, size_of};
use std::num::NonZeroU32;

use rust_lab::e2_record::Record;

/// Three fields in an order that needs padding, laid out as written.
#[repr(C)]
#[allow(dead_code)]
struct AsWritten {
    a: u8,
    b: u32,
    c: u16,
}

/// The same three fields, left to the compiler.
#[allow(dead_code)]
struct Reordered {
    a: u8,
    b: u32,
    c: u16,
}

/// Prints one line for each type.
macro_rules! show {
    ($($t:ty),* $(,)?) => {
        $(println!(
            "{:<22} size {:>2}   align {}",
            stringify!($t),
            size_of::<$t>(),
            align_of::<$t>()
        );)*
    };
}

fn main() {
    println!("-- numbers and their groups");
    show!(u8, u32, u64, f64, bool, char, (u8, u32), [u16; 3], ());

    println!("-- pointers");
    show!(
        &u8,
        &[u8],
        &str,
        &dyn Debug,
        Box<u8>,
        Box<[u8]>,
        Box<dyn Debug>
    );

    println!("-- owners of a heap block");
    show!(String, Vec<u8>, Vec<u64>);

    println!("-- Option, with and without a niche");
    show!(
        Option<u8>,
        Option<u32>,
        Option<NonZeroU32>,
        Option<&u8>,
        Option<Box<u8>>,
        Option<String>,
    );

    println!("-- one struct, two layouts");
    show!(AsWritten, Reordered);

    println!("-- the struct of the exercise");
    show!(Record);
    println!(
        "   offsets: live {}, offset {}, kind {}, length {}, check {}",
        offset_of!(Record, live),
        offset_of!(Record, offset),
        offset_of!(Record, kind),
        offset_of!(Record, length),
        offset_of!(Record, check),
    );
    let fields = size_of::<u8>() * 2 + size_of::<u64>() + size_of::<u32>() + size_of::<u16>();
    println!(
        "   the fields hold {fields} bytes, so {} are padding",
        size_of::<Record>() - fields
    );
}
