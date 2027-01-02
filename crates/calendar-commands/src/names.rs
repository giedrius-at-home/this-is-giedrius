// Calendar's command names, in one place. The dispatcher (`lib.rs`)
// answers them, and a build script can include this file to allow them in
// the app. Plain constants only, and no inner doc comments: a build script
// includes it as it is.

/// Calendar's commands on its own file only (and whether the Google secrets
/// are saved), answered alike wherever the file is.
pub const PLAIN: [&str; 4] = [
    "calendar_status",
    "calendar_entries",
    "calendar_note",
    "calendar_save_note",
];

/// Calendar's commands that ask the web (Open-Meteo, for the weather):
/// answered alike everywhere, but they take a while.
pub const ASKS_THE_WEB: [&str; 1] = ["calendar_weather"];

/// Calendar's commands only the server answers: they hold the Google
/// secrets, the sign-in and the sync.
pub const SERVER_ONLY: [&str; 5] = [
    "calendar_save_client",
    "calendar_connect",
    "calendar_set_role",
    "calendar_sync_now",
    "calendar_disconnect",
];
