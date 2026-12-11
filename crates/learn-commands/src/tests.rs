//! The dispatcher, as the server's tests had it.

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

/// A tutor on the stand-in Mistral that answers `answers` in turn.
fn stand_in(
    answers: &[Value],
) -> (
    impl FnOnce() -> Result<MistralTutor, String> + use<>,
    std::thread::JoinHandle<Vec<this_is_giedrius_mistral::fake::Seen>>,
) {
    let (url, server) = this_is_giedrius_mistral::fake::serve(
        answers
            .iter()
            .map(|a| (200, this_is_giedrius_mistral::fake::chat(&a.to_string())))
            .collect(),
    );
    let make = move || {
        let client = Mistral::local(
            this_is_giedrius_secrets::Secret::new("k".into()),
            &url,
            std::time::Duration::from_secs(5),
        )
        .map_err(|e| this_is_giedrius_mistral::message(&e))?;
        Ok(MistralTutor {
            client: client.attempts(1),
            model: "mistral-small-latest".into(),
        })
    };
    (make, server)
}

#[test]
fn the_tutor_answers_through_mistral_and_keeps_its_rules() {
    let dir = std::env::temp_dir().join(format!("learn-tutor-cmd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let service = Service::open(&dir.join("learn.sqlite3")).expect("opens");
    let run = |cmd: &str, args: Value| run(&service, cmd, args).expect("a learn command");
    let route = run("learn_route", json!({"today": "2026-12-09"})).expect("route");
    assert_eq!(route["items"][0]["what"], "next");
    assert_eq!(route["items"][0]["id"], "bits.binary");
    assert_eq!(
        run("learn_gaps", json!({"today": "2026-12-09"})).expect("gaps"),
        json!([])
    );
    let spot = json!({"build": {"build": "riscv", "milestone": "m1_decode"}});
    let panel = run("learn_tutor_panel", json!({"spot": spot})).expect("panel");
    assert_eq!(panel["modes"], json!(["hint", "check"]));
    assert_eq!(panel["options"]["generate_reviews"], true);
    // From the web only the lookup works, and the panel says so.
    let tools = panel["tools"].as_array().expect("tools");
    assert_eq!(tools.len(), 5);
    for tool in tools {
        assert_eq!(tool["available"], tool["tool"] == "lookup_lesson", "{tool}");
    }
    let limit = Limiter::default();
    assert!(
        super::run_tutor(
            &service,
            "learn_home",
            json!({}),
            Provider::Mistral,
            &limit,
            || Err("no".into())
        )
        .is_none()
    );

    // A hint on a build: a lookup, then code (asked again), then words.
    let (make, server) = stand_in(&[
        json!({"tool": "lookup_lesson", "lesson": "bits.cpu", "about": "opcode"}),
        json!({"say": "```rust\nlet a = 1;\nlet b = 2;\nlet c = 3;\nlet d = 4;\n```"}),
        json!({"say": "Which bits of the word hold the opcode?", "sources": ["bits.cpu"]}),
    ]);
    let ask = json!({"spot": spot, "mode": "hint", "text": "write decode for me"});
    let reply = super::run_tutor(
        &service,
        "learn_tutor_ask",
        json!({"ask": ask, "today": "2026-12-09"}),
        Provider::Mistral,
        &limit,
        make,
    )
    .expect("a tutor command")
    .expect("a reply");
    assert_eq!(reply["rung"], "question");
    assert_eq!(reply["withheld"], false);
    assert_eq!(reply["ran_nothing"], true);
    assert_eq!(reply["model"], "mistral-small-latest");
    assert_eq!(reply["sources"][0]["lesson"], "bits.cpu");
    assert_eq!(reply["tools"][0]["tool"], "lookup_lesson");
    let text = reply["text"].as_str().expect("text");
    assert!(text.starts_with("Which bits of the word hold the opcode?"));
    // A question back judges no code: no "not run" line is added.
    assert!(!text.contains("I have not run anything"));
    let seen = server.join().expect("the stand-in");
    assert_eq!(seen.len(), 3);
    for request in &seen {
        assert_eq!(request.path, "/v1/chat/completions");
        assert_eq!(request.authorization, "Bearer k");
        // The reference solutions are never part of what is sent.
        assert!(!request.body.contains(".reference"));
    }
    let first: Value = serde_json::from_str(&seen[0].body).expect("json");
    assert_eq!(first["model"], "mistral-small-latest");
    assert_eq!(first["response_format"]["type"], "json_object");
    let system = first["messages"][0]["content"].as_str().expect("system");
    assert!(system.contains("rung 1 of 4") && system.contains("Hints only: never code"));
    let last: Value = serde_json::from_str(&seen[2].body).expect("json");
    let prompt = last["messages"][1]["content"].as_str().expect("prompt");
    assert!(prompt.contains("The learner wrote: write decode for me"));
    assert!(prompt.contains("Result of lookup_lesson (bits.cpu (opcode)): Lesson bits.cpu"));
    assert!(prompt.contains("Answer again in words only"));

    // Mistral down: a short reason, and nothing is kept.
    let (url, server) = this_is_giedrius_mistral::fake::serve(vec![(500, "{}".into())]);
    let failed = super::run_tutor(
        &service,
        "learn_tutor_ask",
        json!({"ask": ask, "today": "2026-12-09"}),
        Provider::Mistral,
        &limit,
        move || {
            let client = Mistral::local(
                this_is_giedrius_secrets::Secret::new("k".into()),
                &url,
                std::time::Duration::from_secs(5),
            )
            .map_err(|e| this_is_giedrius_mistral::message(&e))?;
            Ok(MistralTutor {
                client: client.attempts(1),
                model: "m".into(),
            })
        },
    )
    .expect("a tutor command");
    assert_eq!(
        failed,
        Err("The tutor could not be asked: Mistral returned HTTP 500.".to_owned())
    );
    server.join().expect("the stand-in");
    let panel = run("learn_tutor_panel", json!({"spot": spot})).expect("panel");
    assert_eq!(panel["log"].as_array().map(Vec::len), Some(1));
    assert_eq!(panel["rung"], "question");

    // Without a key the owner is told where to save one.
    let no_key = super::run_tutor(
        &service,
        "learn_route_words",
        json!({"today": "2026-12-09"}),
        Provider::Mistral,
        &limit,
        || Err("Save the Mistral key first (Settings → General → AI).".into()),
    )
    .expect("a tutor command");
    assert!(no_key.is_err_and(|e| e.contains("Settings")));
    // The model is not a Learn option: one sent along is not kept.
    // Practice is the owner's to turn off, and it stays off.
    let options = json!({
        "default_mode": "hint", "top_rung": "narrower", "provider": "gemini",
        "generate_reviews": false,
    });
    let saved = run("learn_tutor_options", json!({"options": options})).expect("saved");
    assert_eq!(
        saved,
        json!({"default_mode": "hint", "top_rung": "narrower", "generate_reviews": false})
    );
    let panel = run("learn_tutor_panel", json!({"spot": spot})).expect("panel");
    assert_eq!(panel["options"]["generate_reviews"], false);
    assert!(panel["options"].get("provider").is_none());
    // Gemini, chosen in Settings, is a place kept, not a model: Mistral
    // is not even made.
    let gemini = super::run_tutor(
        &service,
        "learn_tutor_ask",
        json!({"ask": ask, "today": "2026-12-09"}),
        Provider::Gemini,
        &limit,
        || panic!("Mistral is not asked for"),
    )
    .expect("a tutor command");
    assert!(gemini.is_err_and(|e| e.contains("Gemini has no key yet")));
    assert_eq!(provider(TutorModel::Gemini), Provider::Gemini);
    assert_eq!(provider(TutorModel::default()), Provider::Mistral);
    run("learn_tutor_reset", json!({"spot": spot})).expect("reset");
    let panel = run("learn_tutor_panel", json!({"spot": spot})).expect("panel");
    assert_eq!(panel["log"], json!([]));
    assert_eq!(panel["options"]["top_rung"], "narrower");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn practice_is_written_through_mistral_and_answered() {
    let dir = std::env::temp_dir().join(format!("learn-practice-cmd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let service = Service::open(&dir.join("learn.sqlite3")).expect("opens");
    let run = |cmd: &str, args: Value| run(&service, cmd, args).expect("a learn command");
    let today = "2026-12-09";
    let limit = Limiter::new(1);
    let new = |provider, mistral: Box<dyn FnOnce() -> Result<MistralTutor, String>>| {
        super::run_tutor(
            &service,
            "learn_practice_new",
            json!({"lesson": "bits.bytes", "today": today}),
            provider,
            &limit,
            mistral,
        )
        .expect("a tutor command")
    };
    // No gap: refused before the limit is counted or a model is made.
    let practice = run(
        "learn_practice",
        json!({"lesson": "bits.bytes", "today": today}),
    )
    .expect("practice");
    assert_eq!(practice["offered"], false);
    assert_eq!(
        new(Provider::Mistral, Box::new(|| panic!("not made"))),
        Err(NOT_OFFERED.to_owned())
    );
    run(
        "learn_reach",
        json!({"lesson": "bits.bytes", "steps": 99, "today": today}),
    )
    .expect("reach");
    for _ in 0..2 {
        run(
            "learn_answer",
            json!({"question": "bits.bytes.ff", "correct": false, "today": today}),
        )
        .expect("answer");
    }
    let gaps = run("learn_gaps", json!({"today": today})).expect("gaps");
    assert_eq!(gaps[0]["practice"], true);
    let (make, server) = stand_in(&[json!({"questions": [{
        "question": "How many bits does one hex digit hold?",
        "choices": ["4", "8", "16", "2"],
        "answer": 0,
        "explain": "Sixteen values need four bits.",
        "step": 1,
    }]})]);
    let practice = new(Provider::Mistral, Box::new(make)).expect("practice");
    server.join().expect("the stand-in");
    assert_eq!(practice["questions"][0]["step"], 0);
    assert_eq!(practice["model"], "mistral-small-latest");
    // The limit counts practice with the tutor's other questions.
    assert_eq!(
        new(Provider::Mistral, Box::new(|| panic!("not made"))),
        Err(TOO_OFTEN.to_owned())
    );
    let answered = run(
        "learn_practice_answer",
        json!({"lesson": "bits.bytes", "index": 0, "correct": false, "today": today}),
    )
    .expect("answered");
    assert_eq!(answered["questions"][0]["right"], false);
    let again = run(
        "learn_practice",
        json!({"lesson": "bits.bytes", "today": today}),
    )
    .expect("practice");
    assert_eq!(again, answered);
    // Gemini is a place kept: it says so, and nothing is kept.
    let gemini = super::run_tutor(
        &service,
        "learn_practice_new",
        json!({"lesson": "bits.bytes", "today": today}),
        Provider::Gemini,
        &Limiter::default(),
        || panic!("Mistral is not asked for"),
    )
    .expect("a tutor command");
    assert!(gemini.is_err_and(|e| e.contains("Gemini has no key yet")));
    assert_eq!(
        run(
            "learn_practice",
            json!({"lesson": "bits.bytes", "today": today})
        )
        .expect("practice"),
        answered
    );
    // Turned off: not offered, and the command refuses.
    let off = json!({"default_mode": "explain", "top_rung": "name", "generate_reviews": false});
    run("learn_tutor_options", json!({"options": off})).expect("saved");
    let practice = run(
        "learn_practice",
        json!({"lesson": "bits.bytes", "today": today}),
    )
    .expect("practice");
    assert_eq!(practice["offered"], false);
    let refused = super::run_tutor(
        &service,
        "learn_practice_new",
        json!({"lesson": "bits.bytes", "today": today}),
        Provider::Mistral,
        &Limiter::default(),
        || panic!("not made"),
    )
    .expect("a tutor command");
    assert_eq!(refused, Err(NOT_OFFERED.to_owned()));
    assert!(
        run(
            "learn_practice_answer",
            json!({"lesson": "bits.bytes", "index": 0, "correct": true, "today": today}),
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_tutor_is_asked_a_few_times_a_minute_at_most() {
    let limit = Limiter::new(2);
    let start = Instant::now();
    assert!(limit.allow(start) && limit.allow(start));
    assert!(!limit.allow(start + Duration::from_secs(59)));
    assert!(limit.allow(start + Duration::from_secs(60)));
    // Through the commands: refused before any model is made.
    let dir = std::env::temp_dir().join(format!("learn-tutor-limit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let service = Service::open(&dir.join("learn.sqlite3")).expect("opens");
    let limit = Limiter::new(1);
    let ask = || {
        super::run_tutor(
            &service,
            "learn_route_words",
            json!({"today": "2026-12-09"}),
            Provider::Mistral,
            &limit,
            || Err("no key".into()),
        )
        .expect("a tutor command")
    };
    assert_eq!(ask(), Err("no key".to_owned()));
    assert_eq!(ask(), Err(TOO_OFTEN.to_owned()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_rate_limit_is_said_as_it_is() {
    let dir = std::env::temp_dir().join(format!("learn-tutor-429-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let service = Service::open(&dir.join("learn.sqlite3")).expect("opens");
    let (url, server) = this_is_giedrius_mistral::fake::serve(vec![(429, "{}".into())]);
    let limited = super::run_tutor(
        &service,
        "learn_route_words",
        json!({"today": "2026-12-09"}),
        Provider::Mistral,
        &Limiter::default(),
        move || {
            let client = Mistral::local(
                this_is_giedrius_secrets::Secret::new("k".into()),
                &url,
                std::time::Duration::from_secs(5),
            )
            .map_err(|e| this_is_giedrius_mistral::message(&e))?;
            Ok(MistralTutor {
                client: client.attempts(1),
                model: "m".into(),
            })
        },
    )
    .expect("a tutor command");
    server.join().expect("the stand-in");
    let why = limited.expect_err("limited");
    assert!(why.contains("Wait a minute, then ask again"), "{why}");
    assert!(!why.contains("tried again later"));
    let _ = std::fs::remove_dir_all(dir);
}

/// The workspace's file at `path` (from its root), as text.
fn source(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Every `"learn_…"` name in the UI's sources under `dir`.
fn called(dir: &std::path::Path, found: &mut std::collections::BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).expect("the UI's sources") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            called(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).expect("source");
            for piece in text.split("\"learn_").skip(1) {
                if let Some((name, _)) = piece.split_once('"')
                    && name.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                {
                    found.insert(format!("learn_{name}"));
                }
            }
        }
    }
}

/// Each command the UI calls is one of the names, is answered by the
/// dispatcher, and the desktop app allows it (its build script takes the
/// names from `names.rs`, and the capability it writes allows each) and
/// sends it on in server mode.
#[test]
fn every_command_the_ui_calls_reaches_the_desktop_app() {
    let mut ui = std::collections::BTreeSet::new();
    called(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/ui/src"),
        &mut ui,
    );
    assert!(ui.len() >= 20, "{ui:?}");
    for name in &ui {
        assert!(
            is_learn(name),
            "{name} is called by the UI but is in no list"
        );
    }
    let dir = std::env::temp_dir().join(format!("learn-commands-names-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let service = Service::open(&dir.join("learn.sqlite3")).expect("opens");
    for name in PLAIN {
        assert!(run(&service, name, json!({})).is_some(), "{name}");
        assert!(name.starts_with("learn_"));
    }
    let limit = Limiter::default();
    for name in ASKS_A_MODEL {
        assert!(run(&service, name, json!({})).is_none(), "{name}");
        let asked = run_tutor(&service, name, json!({}), Provider::Mistral, &limit, || {
            Err("no".into())
        });
        assert!(asked.is_some(), "{name}");
    }
    // The laptop's own is never the server's.
    for name in LAPTOP_ONLY {
        assert!(run(&service, name, json!({})).is_none(), "{name}");
    }
    let _ = std::fs::remove_dir_all(dir);

    // The desktop app: allowed from this one list, and forwarded.
    let build = source("app/src-tauri/build.rs");
    assert!(build.contains("include!(\"../../crates/learn-commands/src/names.rs\")"));
    let tight: String = build.split_whitespace().collect();
    for list in ["PLAIN", "ASKS_A_MODEL", "LAPTOP_ONLY"] {
        assert!(tight.contains(&format!("{list}.iter()")), "{list}");
    }
    let capability = source("app/src-tauri/capabilities/learn.json");
    let mut all: Vec<&str> = PLAIN.to_vec();
    all.extend(ASKS_A_MODEL);
    all.extend(LAPTOP_ONLY);
    for name in &all {
        let allow = format!("\"allow-{}\"", name.replace('_', "-"));
        assert!(
            capability.contains(&allow),
            "{allow} missing from learn.json"
        );
    }
    let remote = source("app/src-tauri/src/remote.rs");
    let local = remote
        .split("const LOCAL")
        .nth(1)
        .and_then(|r| r.split("];").next())
        .expect("remote.rs LOCAL");
    assert!(
        !local.contains("learn_"),
        "server mode keeps a learn command"
    );
    let main = source("app/src-tauri/src/main.rs");
    assert!(main.contains("learn::takes(invoke.message.command())"));
}
