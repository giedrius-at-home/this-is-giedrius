// Move's command names, in one place. The dispatcher (`lib.rs`) answers
// them, and the desktop app's build script (`app/src-tauri/build.rs`)
// includes this file to allow them in the app. Plain constants only, and
// no inner doc comments: a build script includes it as it is.

/// Move's commands that read and write its own file only, answered alike
/// by the server, the devserver and the desktop app.
pub const PLAIN: [&str; 29] = [
    "move_today",
    "move_settings",
    "move_save_settings",
    "move_layout",
    "move_save_layout",
    "move_workouts",
    "move_save_exercise",
    "move_delete_exercise",
    "move_save_workout",
    "move_save_session",
    "move_delete_workout",
    "move_exercises",
    "move_exercise_history",
    "move_food_day",
    "move_save_food",
    "move_delete_food",
    "move_day_pace",
    "move_next_meal",
    "move_nutrition",
    "move_body",
    "move_save_measurements",
    "move_delete_measurement",
    "move_add_photo",
    "move_photo",
    "move_delete_photo",
    "move_save_scan",
    "move_delete_scan",
    "move_log_dish",
    "move_watch",
];

/// Move's commands that ask Mistral or look a food up on the web (Open
/// Food Facts): the server and the desktop app answer them, with the key
/// saved there; the devserver does not.
pub const ASKS_A_MODEL: [&str; 5] = [
    "move_read_scan",
    "move_sort_foods",
    "move_meal_advice",
    "move_find_products",
    "move_log_session",
];

/// Move's commands only the server answers: the phone's token for the
/// health hook it serves, and the week's overview on its Telegram bot.
pub const SERVER_ONLY: [&str; 3] = [
    "move_hook_access",
    "move_hook_new_token",
    "move_newsletter_now",
];
