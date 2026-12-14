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

/// How the real model cuts what one types, against what it should make of
/// it. Needs a key, so it runs only when asked for:
/// `MISTRAL_API_KEY=… cargo test -p move-commands real_model -- --ignored --nocapture`.
/// Only the made-up lines below are sent.
#[test]
#[ignore = "asks the real model: needs MISTRAL_API_KEY"]
fn the_real_model_cuts_lines_as_they_are_meant() {
    /// A food the line should give: a word of its name, its amount and
    /// unit, and the least and the most it can weigh.
    type Meant = (&'static str, Option<(f64, &'static str)>, f64, f64);
    const LINES: [(&str, &[Meant]); 18] = [
        (
            "9g of chocolate",
            &[("chocolate", Some((9.0, "g")), 9.0, 9.0)],
        ),
        (
            "2 sneetjes volkoren brood met pindakaas",
            &[
                ("bread", Some((2.0, "slice")), 50.0, 90.0),
                ("peanut", None, 10.0, 40.0),
            ],
        ),
        (
            "two eggs and half an avocado",
            &[
                ("egg", Some((2.0, "piece")), 90.0, 130.0),
                ("avocado", Some((0.5, "piece")), 50.0, 110.0),
            ],
        ),
        (
            "a sandwich with chicken, avocado and mayo",
            &[
                ("bread", None, 60.0, 130.0),
                ("chicken", None, 40.0, 110.0),
                ("avocado", None, 30.0, 90.0),
                ("mayo", None, 8.0, 30.0),
            ],
        ),
        ("broodje gezond", &[("", None, 100.0, 350.0)]),
        ("Big Mac at McDonald's", &[("big mac", None, 190.0, 250.0)]),
        ("kapsalon", &[("kapsalon", None, 350.0, 900.0)]),
        (
            "pizza margherita at a restaurant",
            &[("pizza", None, 300.0, 550.0)],
        ),
        (
            "1 tl suiker in de koffie",
            &[
                ("sugar", Some((1.0, "teaspoon")), 3.0, 6.0),
                ("coffee", None, 100.0, 300.0),
            ],
        ),
        (
            "1 eetlepel olijfolie",
            &[("olive oil", Some((1.0, "spoon")), 9.0, 16.0)],
        ),
        ("0,5 l bier", &[("beer", Some((500.0, "ml")), 500.0, 500.0)]),
        (
            "bowl of greek yoghurt with blueberries and honey",
            &[
                ("yog", None, 120.0, 350.0),
                ("blueberr", None, 25.0, 130.0),
                ("honey", None, 5.0, 30.0),
            ],
        ),
        (
            "mozzarella salademaaltijd from lidl",
            &[("salad", Some((1.0, "pack")), 250.0, 500.0)],
        ),
        (
            "150 g chicken breast with 200 g cooked rice and broccoli",
            &[
                ("chicken", Some((150.0, "g")), 150.0, 150.0),
                ("rice", Some((200.0, "g")), 200.0, 200.0),
                ("broccoli", None, 80.0, 250.0),
            ],
        ),
        ("cappuccino", &[("cappuccino", None, 100.0, 300.0)]),
        (
            "Bread, 3 slices",
            &[("bread", Some((3.0, "slice")), 80.0, 130.0)],
        ),
        (
            "6 pieces of salmon sushi",
            &[("sushi", Some((6.0, "piece")), 120.0, 300.0)],
        ),
        ("handje amandelen", &[("almond", None, 15.0, 40.0)]),
    ];
    let key = std::env::var("MISTRAL_API_KEY").expect("MISTRAL_API_KEY");
    let client =
        Mistral::new(this_is_giedrius_secrets::Secret::new(key), TEXT_TIMEOUT).expect("client");
    let names: Vec<String> = LINES.iter().map(|(line, _)| (*line).to_owned()).collect();
    let model =
        std::env::var("MISTRAL_MODEL").unwrap_or_else(|_| "mistral-small-latest".to_owned());
    let answer = client
        .chat_json(
            &model,
            Some(move_core::food::SYSTEM),
            &move_core::food::prompt(&names),
            0.0,
        )
        .unwrap_or_else(|e| panic!("{}", this_is_giedrius_mistral::message(&e)));
    let sorted = move_core::food::parse(&answer, names.len()).expect("reads");
    let mut wrong = Vec::new();
    for ((line, meant), got) in LINES.iter().zip(sorted) {
        let items = got.map(|s| s.items).unwrap_or_default();
        let shown: Vec<String> = items
            .iter()
            .map(|i| format!("{} {:?} {} {:?} g", i.name, i.amount, i.unit, i.grams))
            .collect();
        println!("{line}\n    {}", shown.join(" | "));
        for (name, amount, least, most) in *meant {
            // "Broodje gezond" may be one food or its parts: together.
            let of: Vec<_> = items
                .iter()
                .filter(|i| i.name.to_lowercase().contains(name))
                .collect();
            let grams: f64 = of.iter().filter_map(|i| i.grams).sum();
            let amount_holds = amount
                .is_none_or(|(n, unit)| of.iter().any(|i| i.amount == Some(n) && i.unit == unit));
            if of.is_empty() || !amount_holds || !(*least..=*most).contains(&grams) {
                wrong.push(format!("{line}: {name} as {shown:?}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
