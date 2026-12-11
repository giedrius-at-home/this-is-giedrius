//! Move's commands by name, for the server and the devserver: the
//! dispatcher is `move-commands`, shared with the desktop app, so that the
//! names and what they do are written once. The phone's hook token and the
//! week on Telegram stay the server's own (`main.rs`).

pub use ::move_commands::*;
