//! Exercise 8: a channel that pushes back. The work is in
//! `src/e8_channel.rs`.
//!
//! ```text
//! cargo test --test e8
//! ```

use rust_lab::e8_channel::pipeline;

#[test]
fn everything_arrives() {
    let flow = pipeline(500, 4);
    assert_eq!(flow.received, 500);
}

/// With room for `bound` items, at most `bound + 2` are ever made and not
/// yet taken: the full buffer, one in the producer's hand while it waits to
/// send, and one that the consumer has just taken and not yet counted.
#[test]
fn the_producer_is_held_back() {
    for bound in [1, 4, 16] {
        let flow = pipeline(500, bound);
        assert!(
            flow.high_water <= bound + 2,
            "with a bound of {bound}, {} items were waiting at once",
            flow.high_water
        );
    }
}
