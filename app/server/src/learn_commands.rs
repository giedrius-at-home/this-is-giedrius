//! Learn's commands by name, for the server and the devserver: the
//! dispatcher is `learn-commands`, shared with the desktop app, so that
//! the names and what they do are written once. From here nothing runs
//! the owner's code (`run` and `run_tutor` use `NotHere`).

pub use ::learn_commands::*;
