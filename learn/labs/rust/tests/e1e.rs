//! Exercise 1e. This file does not compile. Read the error, then change who
//! owns and who borrows until it does. Do not copy the data.
//!
//! ```text
//! cargo test --test e1e
//! ```

/// How many different first words the lines have, ignoring case.
fn distinct_first_words(lines: &[&str]) -> usize {
    let mut seen: Vec<&str> = Vec::new();
    for raw in lines {
        let line = raw.to_lowercase();
        let end = line.find(' ').unwrap_or(line.len());
        let word = &line[..end];
        if !seen.contains(&word) {
            seen.push(word);
        }
    }
    seen.len()
}

#[test]
fn first_words_are_counted_once() {
    let lines = [
        "GET /health 200",
        "get /items 200",
        "Post /items 201",
        "DELETE",
    ];
    assert_eq!(distinct_first_words(&lines), 3);
    assert_eq!(distinct_first_words(&[]), 0);
}

/// The rule of the exercise: nothing is copied to get past the compiler.
#[test]
fn nothing_is_copied() {
    let source = include_str!("e1e.rs");
    for copy in ["clone", "to_owned", "to_vec", "to_string"] {
        assert!(
            !source.contains(&format!(".{copy}()")),
            "fix the ownership and leave .{copy}() out"
        );
    }
}
