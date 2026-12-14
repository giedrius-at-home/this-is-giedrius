//! Calendar's commands by name, for the server and the devserver: the
//! dispatcher is `calendar-commands`, shared with the desktop app, so that
//! the names and what they do are written once. The Google sign-in's
//! return and the sync's schedule stay the server's own (`main.rs`).

pub use ::calendar_commands::*;
