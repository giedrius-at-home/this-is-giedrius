//! Exercise 1c. This file does not compile. Read the error, then change who
//! owns and who borrows until it does. Do not copy the data.
//!
//! ```text
//! cargo test --test e1c
//! ```

/// Appends the double of every even number that `v` holds at the start.
fn double_the_evens(v: &mut Vec<u32>) {
    for x in v.iter() {
        if x % 2 == 0 {
            v.push(x * 2);
        }
    }
}

#[test]
fn the_doubles_are_appended_once() {
    let mut v = vec![1, 2, 3, 4];
    double_the_evens(&mut v);
    assert_eq!(v, [1, 2, 3, 4, 4, 8]);
}

/// The rule of the exercise: nothing is copied to get past the compiler.
#[test]
fn nothing_is_copied() {
    let source = include_str!("e1c.rs");
    for copy in ["clone", "to_owned", "to_vec", "to_string"] {
        assert!(
            !source.contains(&format!(".{copy}()")),
            "fix the ownership and leave .{copy}() out"
        );
    }
}
