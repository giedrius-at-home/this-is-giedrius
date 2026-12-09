//! The course's build: a reliable transport over UDP, then RDMA.
//!
//! Its id is `rudp`; the starter crate and its tests will be in
//! `learn/builds/reliable-udp`, and a reference solution in
//! `learn/builds/.reference/reliable-udp`.

use learn_types::Build;

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = false;

pub fn project() -> Build {
    Build::default()
}
