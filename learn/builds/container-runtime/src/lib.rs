//! A small container runtime: it runs a command isolated the way
//! Docker's `runc` isolates it, with its own PID, mount, UTS, IPC and
//! network namespaces, a root filesystem of its own, a cgroup with
//! limits, and an init that collects its children.
//!
//! This crate is the whole public interface, and the tests in `tests/`
//! are its specification. Every body that is yours to write is a
//! `todo!` naming the milestone that fills it in. Work through the
//! milestones in order (see `README.md`); each has one module and one
//! test file:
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
// A parameter of a `todo!()` body is unused until you write the body.
// Delete this line when the last `todo!` is gone.
#![allow(unused_variables)]

pub mod cgroup;
pub mod container;
pub mod init;
pub mod layer;
pub mod mounts;
pub mod spec;
pub mod sys;
pub mod tar;

/// The whole program: do what the arguments (without the program's
/// name) ask, and answer the exit status. `src/main.rs` is only a call
/// of this.
///
/// - A command line [`spec::parse_args`] refuses: print `box: `, the
///   error and a line feed, then [`spec::USAGE`], to the standard
///   error, and answer [`spec::EXIT_USAGE`].
/// - `help`: print [`spec::USAGE`] to the standard output, and answer 0.
/// - `init`: [`init::init_main`]; its answer is the exit status.
/// - `unpack`: read each layer's file and [`layer::unpack`] them into
///   the directory; answer 0.
/// - `run`: [`container::run`]; its answer is the exit status.
///
/// When one of the last three fails, print `box: ` and the error to the
/// standard error and answer [`spec::EXIT_RUNTIME`].
///
/// Milestone 1 needs the first two and the shape of the rest; the
/// other three arms each wait for their own milestone.
pub fn main_with<S: AsRef<str>>(args: &[S]) -> i32 {
    todo!("milestone 1: the program itself")
}
