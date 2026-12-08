//! Exercise 4: the worker's panic must not take `main` down with it. The
//! work is the last lines of `src/bin/unwind.rs`.
//!
//! ```text
//! cargo test --test e4
//! ```

use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn main_survives_the_poisoned_lock() {
    let log = Path::new(env!("CARGO_TARGET_TMPDIR")).join("e4-unwind.log");
    let run = Command::new(env!("CARGO_BIN_EXE_unwind"))
        .arg(&log)
        .output()
        .expect("the program starts");
    let printed = String::from_utf8_lossy(&run.stdout);

    assert!(
        printed.contains("main: join returned Err"),
        "the worker did not panic:\n{printed}"
    );
    assert_eq!(
        run.status.code(),
        Some(0),
        "main ended badly too: take the data out of the poisoned lock"
    );
    assert!(
        printed.contains("steps done before the panic: [1, 2]"),
        "main did not report the two finished steps:\n{printed}"
    );
    // The unwinding dropped the writer, and dropping it wrote its buffer.
    let written = fs::read_to_string(&log).expect("the log is there");
    assert_eq!(written, "step 1 done\nstep 2 done\n");
}
