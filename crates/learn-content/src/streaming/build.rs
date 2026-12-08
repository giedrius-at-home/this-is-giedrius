//! The course's build: a log like Kafka's, and a stream processor on it.

use learn_types::Build;

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = false;

pub fn project() -> Build {
    Build::default()
}
