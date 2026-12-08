//! A small container runtime: it runs a command isolated the way
//! Docker's `runc` isolates it, with its own PID, mount, UTS, IPC and
//! network namespaces, a root filesystem of its own, a cgroup with
//! limits, and an init that collects its children.
//!
//! This crate is the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`); each has one module and one test file:
//!
//! 1. [`spec`]: the command line, parsed into a [`spec::Spec`].
//! 2. [`cgroup`]: a control group, its limits and its counters.
//! 3. [`tar`]: an archive read and written by hand.
//! 4. [`layer`]: image layers unpacked into a directory, with whiteouts.
//! 5. [`mounts`]: the plan of mounts for a root filesystem.
//! 6. [`init`]: the duties of PID 1.
//! 7. [`container`]: the namespaces.
//! 8. [`container`] again: the root filesystem and the whole run.
//!
//! The crate has two layers, and the line between them is strict.
//! Everything that can be worked out without the kernel is a pure
//! function: text and values in, text and values out. Those are tested
//! everywhere. What needs the kernel is small, sits on top of the pure
//! part, and is tested where the kernel allows it: a test that needs a
//! privilege the machine does not give prints one line saying what it
//! skipped, and passes.
//!
//! # Unsafe code
//!
//! `unsafe` is denied in the whole crate except [`sys`], the module of
//! thin wrappers around the system calls. Its documentation states the
//! rule those wrappers keep.

#![deny(unsafe_code)]

pub mod cgroup;
pub mod container;
pub mod init;
pub mod layer;
pub mod mounts;
pub mod spec;
pub mod sys;
pub mod tar;

use std::fs;
use std::io;

use spec::{EXIT_RUNTIME, EXIT_USAGE, Invocation, USAGE};

/// The whole program: do what the arguments (without the program's
/// name) ask, and answer the exit status. `src/main.rs` is only a call
/// of this.
///
/// - A command line [`spec::parse_args`] refuses: print `box: `, the
///   error and a line feed, then [`USAGE`], to the standard error, and
///   answer [`EXIT_USAGE`].
/// - `help`: print [`USAGE`] to the standard output, and answer 0.
/// - `init`: [`init::init_main`]; its answer is the exit status.
/// - `unpack`: read each layer's file and [`layer::unpack`] them into
///   the directory; answer 0.
/// - `run`: [`container::run`]; its answer is the exit status.
///
/// When one of the last three fails, print `box: ` and the error to the
/// standard error and answer [`EXIT_RUNTIME`].
pub fn main_with<S: AsRef<str>>(args: &[S]) -> i32 {
    let invocation = match spec::parse_args(args) {
        Ok(invocation) => invocation,
        Err(error) => {
            eprint!("box: {error}\n{USAGE}");
            return EXIT_USAGE;
        }
    };
    let outcome = match invocation {
        Invocation::Help => {
            print!("{USAGE}");
            Ok(0)
        }
        Invocation::Init(command) => init::init_main(&command),
        Invocation::Unpack { root, layers } => layers
            .iter()
            .map(|layer| {
                fs::read(layer).map_err(|error| {
                    io::Error::new(error.kind(), format!("{}: {error}", layer.display()))
                })
            })
            .collect::<io::Result<Vec<_>>>()
            .and_then(|layers| layer::unpack(&root, &layers).map_err(io::Error::other))
            .map(|()| 0),
        Invocation::Run(spec) => container::run(&spec),
    };
    match outcome {
        Ok(code) => code,
        Err(error) => {
            eprintln!("box: {error}");
            EXIT_RUNTIME
        }
    }
}
