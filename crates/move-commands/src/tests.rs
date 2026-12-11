use serde_json::json;

use super::*;

fn open(name: &str) -> (std::path::PathBuf, Service) {
    let dir = std::env::temp_dir().join(format!("move-commands-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let service = Service::open(&dir.join("move.sqlite3")).expect("opens");
    (dir, service)
}

/// An assistant without the secret store, so without a Mistral key.
fn no_key() -> Assistant {
    Assistant::new(false)
}

/// Each name is in one list only, and the lists are what the dispatchers
/// answer: `run` the plain ones, `Parts::run` those and the model's, and
/// neither the server's own.
#[test]
fn the_lists_are_what_is_answered() {
    let (dir, moves) = open("names");
    let finance = this_is_giedrius_core::service::Service::new(dir.join("finance.sqlite3"));
    let assistant = no_key();
    let parts = Parts {
        moves: &moves,
        finance: &finance,
        assistant: &assistant,
    };
    let all: Vec<&str> = PLAIN
        .iter()
        .chain(ASKS_A_MODEL.iter())
        .chain(SERVER_ONLY.iter())
        .copied()
        .collect();
    for (i, name) in all.iter().enumerate() {
        assert!(name.starts_with("move_"), "{name}");
        assert!(!all[i + 1..].contains(name), "{name} twice");
        assert!(is_move(name));
    }
    // Arguments that are missing are an error, never a panic; a delete or
    // save is not made with them.
    for name in PLAIN {
        assert!(run(&moves, name, Value::Null).is_some(), "{name}");
        assert!(parts.run(name, Value::Null).is_some(), "{name}");
    }
    for name in ASKS_A_MODEL {
        assert!(run(&moves, name, Value::Null).is_none(), "{name}");
        assert!(parts.run(name, Value::Null).is_some(), "{name}");
    }
    for name in SERVER_ONLY {
        assert!(run(&moves, name, Value::Null).is_none(), "{name}");
        assert!(parts.run(name, Value::Null).is_none(), "{name}");
    }
    assert!(!is_move("move_wish"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without a Mistral key the log still answers, and a question to the
/// model says where to save the key.
#[test]
fn without_a_key_the_log_still_works() {
    let (dir, moves) = open("no-key");
    let finance = this_is_giedrius_core::service::Service::new(dir.join("finance.sqlite3"));
    let assistant = no_key();
    let parts = Parts {
        moves: &moves,
        finance: &finance,
        assistant: &assistant,
    };
    let date = "2026-12-11";
    let today = parts.run("move_today", json!({ "date": date }));
    assert!(matches!(today, Some(Ok(_))), "{today:?}");
    let advice = parts.run("move_meal_advice", json!({ "date": date, "hour": 12 }));
    assert_eq!(advice, Some(Err(NO_KEY.to_owned())));
    let session = parts.run(
        "move_log_session",
        json!({ "answers": serde_json::to_value(move_types::SessionAnswers::default()).unwrap() }),
    );
    assert!(matches!(session, Some(Err(_))), "{session:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
