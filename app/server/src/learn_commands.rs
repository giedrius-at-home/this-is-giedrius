//! Learn's commands by name (all start with `learn_`), with their
//! arguments as the UI sends them, for the server and the devserver.
//! The tutor's commands that ask a model ([`ASKS_A_MODEL`]) are the
//! server's own: it holds the Mistral key.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use learn_core::Service;
use learn_core::tutor::practice::NOT_OFFERED;
use learn_core::tutor::tools::NotHere;
use learn_core::tutor::{self, Model};
use learn_types::tutor::{Ask, Decision, Options, Provider, Spot};
use serde_json::Value;
use this_is_giedrius_core::ai::BackendError;
use this_is_giedrius_mistral::Mistral;
use this_is_giedrius_types::ai::TutorModel;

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
        "learn_route" => text("today").and_then(|t| ok(service.route(&t))),
        "learn_gaps" => text("today").and_then(|t| ok(service.gaps(&t))),
        "learn_decide_gap" => text("lesson").and_then(|lesson| {
            let decision: Decision = arg(args.clone(), "decision")?;
            ok(service.decide_gap(&lesson, decision, &text("today")?))
        }),
        // From the server nothing runs the owner's code: the tools that
        // do come with the desktop app.
        "learn_tutor_panel" => arg::<Spot>(args.clone(), "spot")
            .and_then(|spot| ok(service.tutor_panel(&spot, &NotHere))),
        "learn_tutor_options" => arg::<Options>(args.clone(), "options")
            .and_then(|options| ok(service.save_tutor_options(options))),
        "learn_tutor_reset" => {
            arg::<Spot>(args.clone(), "spot").and_then(|spot| ok(service.tutor_reset(&spot)))
        }
        "learn_practice" => {
            text("lesson").and_then(|lesson| ok(service.practice(&lesson, &text("today")?)))
        }
        "learn_practice_answer" => text("lesson").and_then(|lesson| {
            let index: usize = arg(args.clone(), "index")?;
            let correct: bool = arg(args.clone(), "correct")?;
            ok(service.answer_practice(&lesson, index, correct, &text("today")?))
        }),
        _ => return None,
    })
}

/// The tutor's commands that ask a model.
pub const ASKS_A_MODEL: [&str; 3] = ["learn_tutor_ask", "learn_route_words", "learn_practice_new"];

/// Questions to a model the tutor's commands may put in one minute, all
/// told.
pub const ASKS_PER_MINUTE: usize = 10;

/// Said when the tutor was asked too often.
pub const TOO_OFTEN: &str =
    "The tutor was asked too often in the last minute. Wait a little, then ask again.";

/// A simple cap on the tutor's commands that ask a model: so many in any
/// minute.
#[derive(Debug)]
pub struct Limiter {
    per_minute: usize,
    asked: Mutex<VecDeque<Instant>>,
}

impl Default for Limiter {
    fn default() -> Self {
        Self::new(ASKS_PER_MINUTE)
    }
}

impl Limiter {
    pub fn new(per_minute: usize) -> Self {
        Self {
            per_minute,
            asked: Mutex::new(VecDeque::new()),
        }
    }

    /// Whether one more may be asked at `now`; it is counted when it may.
    pub fn allow(&self, now: Instant) -> bool {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        while asked
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= Duration::from_secs(60))
        {
            asked.pop_front();
        }
        if asked.len() >= self.per_minute {
            return false;
        }
        asked.push_back(now);
        true
    }
}

/// The tutor's model as chosen in Settings → General → AI.
pub fn provider(model: TutorModel) -> Provider {
    match model {
        TutorModel::Mistral => Provider::Mistral,
        TutorModel::Gemini => Provider::Gemini,
    }
}

/// The tutor on Mistral: the key and the model's name are Settings'.
#[derive(Debug)]
pub struct MistralTutor {
    pub client: Mistral,
    pub model: String,
}

impl Model for MistralTutor {
    fn name(&self) -> String {
        self.model.clone()
    }

    fn ask(&self, system: &str, prompt: &str) -> Result<String, String> {
        self.client
            .chat_json(&self.model, Some(system), prompt, 0.2)
            .map_err(|e| {
                let why = match e {
                    // The client's own tries are spent: nothing tries again.
                    BackendError::Status(429) => {
                        "Mistral is limiting how often it is asked. Wait a minute, then ask again."
                            .to_owned()
                    }
                    e => this_is_giedrius_mistral::message(&e),
                };
                format!("The tutor could not be asked: {why}")
            })
    }
}

/// Run one of [`ASKS_A_MODEL`] with `provider`, the model the owner
/// chose in Settings: `mistral` makes the Mistral one (a client with the
/// stored key, and the model's name) and is not called for another
/// choice. Refused, before any model is made, past `limit`. `None` when
/// `cmd` is not one of these.
pub fn run_tutor(
    service: &Service,
    cmd: &str,
    args: Value,
    provider: Provider,
    limit: &Limiter,
    mistral: impl FnOnce() -> Result<MistralTutor, String>,
) -> Option<Result<Value, String>> {
    if !ASKS_A_MODEL.contains(&cmd) {
        return None;
    }
    let answer = || {
        let today: String = arg(args.clone(), "today")?;
        // Practice where it is not offered is refused before it counts
        // against the limit or a model is made.
        let lesson = if cmd == "learn_practice_new" {
            let lesson: String = arg(args.clone(), "lesson")?;
            if !service.practice(&lesson, &today)?.offered {
                return Err(NOT_OFFERED.to_owned());
            }
            lesson
        } else {
            String::new()
        };
        if !limit.allow(Instant::now()) {
            return Err(TOO_OFTEN.to_owned());
        }
        let model: Box<dyn Model> = match tutor::slot(provider) {
            Some(other) => other,
            None => Box::new(mistral()?),
        };
        if cmd == "learn_route_words" {
            return ok(service.route_in_words(&today, model.as_ref()));
        }
        if cmd == "learn_practice_new" {
            return ok(service.new_practice(&lesson, &today, model.as_ref()));
        }
        let ask: Ask = arg(args.clone(), "ask")?;
        ok(service.ask_tutor(&ask, &today, model.as_ref(), &NotHere))
    };
    Some(answer())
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
}
