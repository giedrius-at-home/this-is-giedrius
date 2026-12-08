//! Exercise 4: a thread panics while it holds a lock and an open file.
//!
//! Build it and run the program itself, since `cargo run` would hide the
//! exit status behind its own:
//!
//! ```text
//! cargo build --bin unwind
//! ./target/debug/unwind
//! echo $?
//! ```
//!
//! The work: `main` must report the steps that were finished before the
//! panic and exit with status 0. `cargo test --test e4` checks it.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::{Arc, Mutex};
use std::thread;

/// A value that says when it is dropped.
struct Noisy(&'static str);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("  drop: {}", self.0);
    }
}

fn main() {
    // The log's path: the first argument, or `unwind.log` here.
    let path = std::env::args().nth(1);
    let path = path.unwrap_or_else(|| "unwind.log".to_owned());
    // The steps finished so far, shared between the two threads.
    let done = Arc::new(Mutex::new(Vec::new()));

    let worker = {
        let done = Arc::clone(&done);
        thread::Builder::new()
            .name("worker".to_owned())
            .spawn(move || {
                let _first = Noisy("first (declared before the lock)");
                let mut steps = done.lock().expect("nobody has panicked yet");
                let file = File::create(&path).expect("the log can be created");
                let mut log = BufWriter::new(file);
                let _last = Noisy("last (declared after the file)");
                for step in 1..=3 {
                    if step == 3 {
                        panic!("step 3 failed");
                    }
                    steps.push(step);
                    writeln!(log, "step {step} done").expect("the log can be written");
                }
            })
            .expect("a thread can be started")
    };

    match worker.join() {
        Ok(()) => println!("main: the worker finished"),
        Err(_) => println!("main: join returned Err, the worker panicked"),
    }

    // The exercise is this line.
    let steps = done.lock().unwrap();
    println!("main: steps done before the panic: {:?}", *steps);
}
