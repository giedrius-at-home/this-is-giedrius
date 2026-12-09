//! The course's build: diagnose and repair your own machines.
//!
//! Its id is `hwdoc`; the starter crate and its tests will be in
//! `learn/builds/hw-doctor`, and a reference solution in
//! `learn/builds/.reference/hw-doctor`.

use learn_types::Build;

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = false;

pub fn project() -> Build {
    Build::default()
}
