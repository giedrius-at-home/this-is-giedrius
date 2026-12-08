//! Exercise 3: one copy of `tabulate`, not four. The work is in
//! `src/bin/dynamic.rs`.
//!
//! ```text
//! cargo test --test e3
//! ```
//!
//! The test asks `nm` for the symbols of the two programs, so `nm` has to
//! be installed (it comes with the C compiler).

use std::process::Command;

/// How many symbols of the program at `path` have `tabulate` in their name.
fn copies(path: &str) -> usize {
    let nm = Command::new("nm")
        .arg(path)
        .output()
        .expect("nm could not be started");
    assert!(nm.status.success(), "nm failed on {path}");
    let symbols = String::from_utf8_lossy(&nm.stdout);
    symbols.lines().filter(|l| l.contains("tabulate")).count()
}

/// What the program at `path` prints.
fn printed(path: &str) -> String {
    let run = Command::new(path).output().expect("the program starts");
    assert!(run.status.success(), "{path} failed");
    String::from_utf8_lossy(&run.stdout).into_owned()
}

#[test]
fn the_generic_function_is_compiled_once_for_each_type() {
    assert_eq!(copies(env!("CARGO_BIN_EXE_mono")), 4);
}

#[test]
fn the_dyn_function_is_compiled_once() {
    assert_eq!(
        copies(env!("CARGO_BIN_EXE_dynamic")),
        1,
        "dynamic.rs still has a copy of tabulate for each type: take &[&dyn Shape]"
    );
}

#[test]
fn both_programs_print_the_same() {
    assert_eq!(
        printed(env!("CARGO_BIN_EXE_dynamic")),
        printed(env!("CARGO_BIN_EXE_mono"))
    );
}
