//! Exercise 6: Cargo runs this program before it compiles the crate.
//!
//! It builds the C library in `ffi/` by hand, in the two steps a Makefile
//! would take, and then tells Cargo where the library is. The `cc` crate
//! does the same work for crates that may have dependencies.
//!
//! `cargo build -vv` shows what it runs and prints.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    // Cargo gives every build script a folder of its own under `target`.
    let out = PathBuf::from(env::var("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let object = out.join("stats.o");
    let library = out.join("libstats.a");

    // 1. Compile: ffi/stats.c becomes the object file stats.o. `-fPIC`
    //    makes code that works at any address, as a Rust program's does.
    let mut compile = Command::new("cc");
    compile.args(["-c", "-O2", "-Wall", "-fPIC", "ffi/stats.c", "-o"]);
    run(compile.arg(&object));

    // 2. Archive: stats.o goes into the static library libstats.a.
    let mut archive = Command::new("ar");
    run(archive.arg("rcs").arg(&library).arg(&object));

    // 3. Tell Cargo: look in that folder, and link `stats` statically.
    println!("cargo::rustc-link-search=native={}", out.display());
    println!("cargo::rustc-link-lib=static=stats");
    // Run this script again only when the C source changes.
    println!("cargo::rerun-if-changed=ffi/stats.c");
    println!("cargo::rerun-if-changed=ffi/stats.h");
}

/// Runs `command` and stops the build if it fails.
fn run(command: &mut Command) {
    println!("build.rs runs: {command:?}");
    let status = command
        .status()
        .unwrap_or_else(|e| panic!("{command:?} could not be started: {e}"));
    assert!(status.success(), "{command:?} failed");
}
