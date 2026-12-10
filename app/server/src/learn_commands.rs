//! Learn's commands by name (all start with `learn_`), with their
//! arguments as the UI sends them, for the server and the devserver.

use learn_core::Service;
use serde_json::Value;

use crate::commands::{arg, ok};

/// Run `cmd`; `None` when it is not one of these.
pub fn run(service: &Service, cmd: &str, args: Value) -> Option<Result<Value, String>> {
    let text = |name: &str| arg::<String>(args.clone(), name);
    Some(match cmd {
        "learn_home" => text("today").and_then(|t| ok(service.home(&t))),
        "learn_course" => text("id").and_then(|id| ok(service.course(&id))),
        "learn_lesson" => text("id").and_then(|id| ok(service.lesson(&id))),
        "learn_reach" => text("lesson").and_then(|lesson| {
            let steps: u32 = arg(args.clone(), "steps")?;
            ok(service.reach(&lesson, steps, &text("today")?))
        }),
        "learn_answer" => text("question").and_then(|question| {
            let correct: bool = arg(args.clone(), "correct")?;
            ok(service.answer(&question, correct, &text("today")?))
        }),
        "learn_reviews" => text("today").and_then(|t| ok(service.reviews(&t))),
        "learn_build" => text("id").and_then(|id| ok(service.build(&id))),
        "learn_set_milestone" => text("build").and_then(|build| {
            let done: bool = arg(args.clone(), "done")?;
            ok(service.set_milestone(&build, &text("milestone")?, done, &text("today")?))
        }),
        "learn_add_measurement" => text("build").and_then(|build| {
            let value: f64 = arg(args.clone(), "value")?;
            ok(service.add_measurement(
                &build,
                &text("measure")?,
                value,
                &text("note")?,
                &text("today")?,
            ))
        }),
        "learn_delete_measurement" => text("id").and_then(|id| ok(service.delete_measurement(&id))),
        "learn_publish" => {
            text("build").and_then(|build| ok(service.publish(&build, &text("url")?)))
        }
        _ => return None,
    })
}

/// Where Learn keeps its data: `LEARN_DB`, or `learn.sqlite3` in the
/// application's data folder.
pub fn db_path() -> Result<std::path::PathBuf, String> {
    match std::env::var_os("LEARN_DB") {
        Some(path) => Ok(path.into()),
        None => this_is_giedrius_storage::data_dir()
            .map(|dir| dir.join("learn.sqlite3"))
            .map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn commands_take_the_arguments_the_ui_sends() {
        let dir = std::env::temp_dir().join(format!("learn-commands-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let service = Service::open(&dir.join("learn.sqlite3")).expect("opens");
        let run = |cmd: &str, args: Value| run(&service, cmd, args).expect("a learn command");
        let home = run("learn_home", json!({"today": "2026-12-08"})).expect("home");
        assert_eq!(home["next"]["lesson"], "bits.binary");
        let lesson = run("learn_lesson", json!({"id": "bits.binary"})).expect("lesson");
        assert!(lesson["steps"].as_array().is_some_and(|s| s.len() > 5));
        run(
            "learn_reach",
            json!({"lesson": "bits.binary", "steps": 2, "today": "2026-12-08"}),
        )
        .expect("reach");
        run(
            "learn_answer",
            json!({"question": "bits.binary.three", "correct": false, "today": "2026-12-08"}),
        )
        .expect("answer");
        let due = run("learn_reviews", json!({"today": "2026-12-09"})).expect("reviews");
        assert_eq!(due[0]["question"]["id"], "bits.binary.three");
        assert!(run("learn_course", json!({"id": "nothing"})).is_err());
        assert!(run("learn_reach", json!({"lesson": "bits.binary"})).is_err());
        assert!(super::run(&service, "move_today", json!({})).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
