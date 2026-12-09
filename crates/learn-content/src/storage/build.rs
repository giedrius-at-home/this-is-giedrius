//! The course's build: a parallel filesystem of your own, then a real one.
//!
//! Its id is `pfs`; the starter crate and its tests will be in
//! `learn/builds/mini-pfs`, and a reference solution in
//! `learn/builds/.reference/mini-pfs`.

use learn_types::Build;

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = false;

pub fn project() -> Build {
    Build::default()
}
