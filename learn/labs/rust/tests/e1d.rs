//! Exercise 1d. This file does not compile. Read the error, then change who
//! owns and who borrows until it does. Do not copy the data.
//!
//! ```text
//! cargo test --test e1d
//! ```

/// Stores `line` in `log` and returns the length of its first word.
fn keep(log: &mut Vec<String>, line: String) -> usize {
    let method = line.split(' ').next().unwrap_or("");
    log.push(line);
    method.len()
}

#[test]
fn the_line_is_kept_and_its_first_word_measured() {
    let mut log = Vec::new();
    let n = keep(&mut log, String::from("DELETE /items/7 204"));
    assert_eq!(n, 6);
    assert_eq!(log, ["DELETE /items/7 204"]);
}

/// The rule of the exercise: nothing is copied to get past the compiler.
#[test]
fn nothing_is_copied() {
    let source = include_str!("e1d.rs");
    for copy in ["clone", "to_owned", "to_vec", "to_string"] {
        assert!(
            !source.contains(&format!(".{copy}()")),
            "fix the ownership and leave .{copy}() out"
        );
    }
}
