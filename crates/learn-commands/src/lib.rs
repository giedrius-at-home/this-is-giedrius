//! Learn's commands by name (all start with `learn_`), with their
//! arguments as the UI sends them, for the server, the devserver and the
//! desktop app. The names are in `names.rs`, the one list of them: the
//! desktop app's build script allows the same list. The tutor's commands
//! that ask a model ([`ASKS_A_MODEL`]) need the Mistral key: the server
//! holds it, and so does the desktop app in local mode.
//!
//! Where nothing runs the owner's code (the server, the devserver) the
//! tools are [`NotHere`]; the desktop app passes its own, from the
//! `laptop` part (feature `laptop`).

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use learn_core::Service;
use learn_core::tutor::practice::NOT_OFFERED;
use learn_core::tutor::tools::{NotHere, Tools};
use learn_core::tutor::{self, Model};
use learn_types::tutor::{Ask, Decision, Options, Provider, Spot};
use serde_json::Value;
use this_is_giedrius_core::ai::BackendError;
use this_is_giedrius_mistral::Mistral;
use this_is_giedrius_types::ai::TutorModel;

#[cfg(feature = "laptop")]
pub mod laptop;
mod names;

pub use names::{ASKS_A_MODEL, LAPTOP_ONLY, PLAIN};

/// Whether `cmd` is one of Learn's commands, in any of the lists.
pub fn is_learn(cmd: &str) -> bool {
    PLAIN.contains(&cmd) || ASKS_A_MODEL.contains(&cmd) || LAPTOP_ONLY.contains(&cmd)
}

fn ok<T: serde::Serialize>(result: Result<T, String>) -> Result<Value, String> {
    result.and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
}

/// The command argument `name`, as Tauri would pass it.
fn arg<T: serde::de::DeserializeOwned>(mut args: Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args.get_mut(name).map(Value::take).unwrap_or(Value::Null))
        .map_err(|e| e.to_string())
}

/// Run `cmd`, one of [`PLAIN`], where nothing runs the owner's code;
/// `None` when it is not one of these.
pub fn run(service: &Service, cmd: &str, args: Value) -> Option<Result<Value, String>> {
    run_with(service, cmd, args, &NotHere)
}

/// [`run`] with `tools`, the tools that run code where the tutor runs.
pub fn run_with(
    service: &Service,
    cmd: &str,
    args: Value,
    tools: &dyn Tools,
) -> Option<Result<Value, String>> {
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
        // From the server nothing runs the owner's code (`NotHere`): the
        // tools that do are the desktop app's.
        "learn_tutor_panel" => {
            arg::<Spot>(args.clone(), "spot").and_then(|spot| ok(service.tutor_panel(&spot, tools)))
        }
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
/// `cmd` is not one of these. Nothing runs the owner's code.
pub fn run_tutor(
    service: &Service,
    cmd: &str,
    args: Value,
    provider: Provider,
    limit: &Limiter,
    mistral: impl FnOnce() -> Result<MistralTutor, String>,
) -> Option<Result<Value, String>> {
    run_tutor_with(service, cmd, args, provider, limit, mistral, &NotHere)
}

/// [`run_tutor`] with `tools`, the tools that run code where the tutor
/// runs.
pub fn run_tutor_with(
    service: &Service,
    cmd: &str,
    args: Value,
    provider: Provider,
    limit: &Limiter,
    mistral: impl FnOnce() -> Result<MistralTutor, String>,
    tools: &dyn Tools,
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
        ok(service.ask_tutor(&ask, &today, model.as_ref(), tools))
    };
    Some(answer())
}

/// Tell Learn the days away from home as Money's events (`finance`) have
/// them now, and what the owner says they can and cannot do, before it is asked anything; days that cannot be read are none.
pub fn follow_events(learn: &Service, finance: &this_is_giedrius_core::service::Service) {
    let days = finance
        .other_days()
        .inspect_err(|why| eprintln!("learn: the events' days could not be read ({why})"))
        .unwrap_or_default();
    learn.set_can_do(finance.can_do());
    learn.set_away(
        days.into_iter()
            .filter(|d| d.away)
            .map(|d| learn_core::Away {
                event: d.name,
                from: d.from,
                to: d.to,
            })
            .collect(),
    );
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
mod tests;
