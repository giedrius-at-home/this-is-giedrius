//! Exercise 6, the other direction: a Rust function for a C program.
//!
//! This file is not part of the crate. It is compiled on its own into a
//! static library, which `ffi/main.c` is then linked with:
//!
//! ```text
//! rustc --edition 2024 -O -C panic=abort --crate-type staticlib ffi/export.rs -o target/libexport.a
//! cc ffi/main.c target/libexport.a -o target/from_c
//! ```
//!
//! As it stands the second command fails. Read what the linker says, look
//! at the library's symbols with `nm`, and change the function's first line
//! so that a C program can find it and call it.

use std::slice;

/// The FNV-1a hash of the `len` bytes at `bytes`: a small checksum.
///
/// # Safety
///
/// `bytes` must not be null, even when `len` is 0, and must point at `len` bytes that can be read and that nothing changes during the call.
pub unsafe fn lab_fnv1a(bytes: *const u8, len: usize) -> u32 {
    // SAFETY: the caller promises a non-null `bytes` with `len` readable, unchanging bytes.
    let bytes = unsafe { slice::from_raw_parts(bytes, len) };
    let mut hash: u32 = 0x811C_9DC5;
    for byte in bytes {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}
