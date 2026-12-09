//! The course's build: provision, monitor, break, repair.
//!
//! Its id is `watch`; the starter crate and its tests will be in
//! `learn/builds/cluster-watch`, and a reference solution in
//! `learn/builds/.reference/cluster-watch`.

use learn_types::Build;

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = false;

pub fn project() -> Build {
    Build::default()
}
