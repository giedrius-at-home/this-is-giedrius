//! Exercise 5: a buffer of bytes seen as `u32`s, without copying it.
//!
//! This is what a zero-copy reader does with a file it has mapped or read:
//! the bytes stay where they are, and only the type of the view changes.
//!
//! The function below has a bug. Find it by reasoning before you run
//! anything: write down everything `slice::from_raw_parts` needs to be true
//! (its documentation lists it under "Safety"), and check each point against
//! what the function knows about `bytes`. Then make the function sound: it
//! returns `None` whenever the bytes cannot be seen as `u32`s, and its
//! `// SAFETY:` comment says why the call is allowed.
//!
//! ```text
//! cargo test --test e5
//! ```

use std::slice;

/// The bytes of `bytes` as a slice of `u32` in the machine's byte order,
/// in place. `None` when they cannot be seen that way.
pub fn as_u32s(bytes: &[u8]) -> Option<&[u32]> {
    let first = bytes.as_ptr().cast::<u32>();
    // SAFETY: (to be written)
    Some(unsafe { slice::from_raw_parts(first, bytes.len()) })
}
