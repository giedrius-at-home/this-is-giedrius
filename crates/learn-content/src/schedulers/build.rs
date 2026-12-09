//! The course's build: a cluster on your own laptops, and a backfill
//! simulator.
//!
//! Its id is `backfill`; the starter crate and its tests will be in
//! `learn/builds/backfill-sim`, and a reference solution in
//! `learn/builds/.reference/backfill-sim`.

use learn_types::Build;

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = false;

pub fn project() -> Build {
    Build::default()
}
