//! Exercise 1a. This file does not compile. Read the error, then change who
//! owns and who borrows until it does. Do not copy the data.
//!
//! ```text
//! cargo test --test e1a
//! ```

/// A batch of rows. It is not `Clone`: a real one may hold a gigabyte.
struct Batch {
    rows: Vec<u32>,
}

/// The sum of the batch's rows.
fn total(batch: Batch) -> u32 {
    batch.rows.iter().sum()
}

#[test]
fn a_batch_is_summed_and_still_there() {
    let batch = Batch {
        rows: vec![3, 4, 5],
    };
    let sum = total(batch);
    assert_eq!(sum, 12);
    assert_eq!(batch.rows.len(), 3);
}

/// The rule of the exercise: nothing is copied to get past the compiler.
#[test]
fn nothing_is_copied() {
    let source = include_str!("e1a.rs");
    for copy in ["clone", "to_owned", "to_vec", "to_string"] {
        assert!(
            !source.contains(&format!(".{copy}()")),
            "fix the ownership and leave .{copy}() out"
        );
    }
}
