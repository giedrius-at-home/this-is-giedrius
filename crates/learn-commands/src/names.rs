// Learn's command names, in one place. The dispatcher (`lib.rs`) answers
// them, and the desktop app's build script (`app/src-tauri/build.rs`)
// includes this file to allow them in the app. Plain constants only, and
// no inner doc comments: a build script includes it as it is.

/// Learn's commands that ask no model, answered alike by the server, the
/// devserver and the desktop app.
pub const PLAIN: [&str; 19] = [
    "learn_home",
    "learn_course",
    "learn_lesson",
    "learn_reach",
    "learn_answer",
    "learn_reviews",
    "learn_build",
    "learn_set_milestone",
    "learn_add_measurement",
    "learn_delete_measurement",
    "learn_publish",
    "learn_route",
    "learn_gaps",
    "learn_decide_gap",
    "learn_tutor_panel",
    "learn_tutor_options",
    "learn_tutor_reset",
    "learn_practice",
    "learn_practice_answer",
];

/// The tutor's commands that ask a model.
pub const ASKS_A_MODEL: [&str; 3] = ["learn_tutor_ask", "learn_route_words", "learn_practice_new"];

/// Learn's commands only the desktop app answers, in local mode: the
/// folder the tutor's tools run the owner's builds in.
pub const LAPTOP_ONLY: [&str; 1] = ["learn_builds_folder"];
